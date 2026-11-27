//! After an agent turn that changed the worktree: the checks run in the background (1 run per
//! thread at a time; turns during a run → 1 more run after it), branch first, then the base.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use super::ledger::{self, Ledger};
use super::{Config, Kind, Run, State, base, gate, run, security};

/// Threads with a run under way in this process → another run is due after it.
static RUNNING: Mutex<Option<HashMap<String, bool>>> = Mutex::new(None);

fn with<T>(apply: impl FnOnce(&mut HashMap<String, bool>) -> T) -> T {
    let mut guard = RUNNING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);

    apply(guard.get_or_insert_with(HashMap::new))
}

/// An agent turn of thread ID ended in DIR: the checks run when the worktree moved since the
/// ledger's last run.
pub(crate) fn after_turn(id: &str, dir: &Path) {
    let Some(tree) = crate::engine::edits::tree(dir) else {
        return;
    };

    if ledger::load(id).is_some_and(|ledger| ledger.tree == tree && ledger.at > 0) {
        return;
    }

    let claimed = with(|running| {
        if let Some(again) = running.get_mut(id) {
            *again = true;
            return false;
        }

        running.insert(id.to_string(), false);
        true
    });

    if !claimed {
        return;
    }

    let (id, dir) = (id.to_string(), dir.to_path_buf());

    std::thread::spawn(move || run_until_settled(&id, &dir, tree));
}

fn run_until_settled(id: &str, dir: &Path, mut tree: String) {
    loop {
        check_all(id, dir, &tree);

        let again = take_again(id);

        match crate::engine::edits::tree(dir) {
            Some(now) if again && now != tree => tree = now,
            _ => break,
        }
    }

    with(|running| running.remove(id));
}

/// A turn came during thread ID's run: true, the flag cleared. Else its entry goes.
fn take_again(id: &str) -> bool {
    with(|running| {
        let again = running.get(id).copied().unwrap_or_default();

        if !again {
            running.remove(id);
            return false;
        }

        running.insert(id.to_string(), false);
        true
    })
}

/// Every check of thread ID on tree TREE of DIR, then the base; the ledger after each.
pub(crate) fn check_all(id: &str, dir: &Path, tree: &str) {
    let pid = std::process::id();

    ledger::update(id, |ledger| ledger.running = pid);

    let config = super::config::load(dir);
    let base_commit = base::commit(dir).unwrap_or_else(|| "HEAD".into());
    let added = security::added_lines(dir, &base_commit);
    let changed = changed_files(dir, &base_commit);
    let previous = ledger::load(id).unwrap_or_default();

    let confirmed = match &config {
        Some(Ok(config)) => config.clone(),
        _ => Config::default(),
    };

    let mut runs: Vec<Run> = confirmed
        .commands()
        .into_iter()
        .map(|(kind, command)| command_run(dir, kind, &command, &confirmed, &changed))
        .collect();

    runs.push(security::secrets(&added));
    runs.push(deps_run(dir, &base_commit, &changed, &previous));

    ledger::update(id, |ledger| {
        ledger.tree = tree.to_string();
        ledger.at = crate::engine::now_ms();
        ledger.unconfirmed = config.is_none();
        ledger.config_error = config
            .as_ref()
            .and_then(|loaded| loaded.clone().err())
            .unwrap_or_default();
        ledger.runs = runs;
        ledger.untested = gate::untested(&changed);
    });

    base_runs(id, dir, &base_commit, &confirmed);
    ledger::update(id, |ledger| ledger.running = 0);
}

fn base_runs(id: &str, dir: &Path, commit: &str, config: &Config) {
    if config.commands().is_empty() {
        return;
    }

    let fresh = ledger::load(id)
        .and_then(|ledger| ledger.base)
        .is_some_and(|base| base.commit == commit);

    if fresh {
        return;
    }

    let base = base::runs(dir, commit, config, |worktree| {
        config
            .commands()
            .into_iter()
            .map(|(kind, command)| command_run(worktree, kind, &command, config, &[]))
            .collect()
    });

    ledger::update(id, |ledger: &mut Ledger| ledger.base = Some(base));
}

/// 1 repo command as a ledger run.
fn command_run(dir: &Path, kind: Kind, command: &str, config: &Config, changed: &[String]) -> Run {
    let timeout = Duration::from_secs(config.timeout.max(1) * 60);

    let output = match run::shell(dir, command, timeout) {
        Ok(output) => output,
        Err(error) => {
            return Run {
                kind,
                command: command.to_string(),
                state: State::Fail,
                note: error,
                ..Run::default()
            };
        }
    };

    let (passed, failed) = if kind == Kind::Test {
        run::counts(&output.text)
    } else {
        (None, None)
    };

    let red = !output.passed();

    Run {
        kind,
        command: command.to_string(),
        state: if red { State::Fail } else { State::Pass },
        exit: output.exit,
        passed,
        failed,
        seconds: output.seconds,
        digest: if red {
            crate::domain::ship::digest(&output.text)
        } else {
            String::new()
        },
        markers: if red {
            run::markers(&output.text, changed)
        } else {
            Vec::new()
        },
        note: if output.timed_out {
            format!("timeout after {} min", config.timeout)
        } else {
            String::new()
        },
        ..Run::default()
    }
}

/// osv-scanner only when the changed lockfiles differ from the last scan.
fn deps_run(dir: &Path, base: &str, changed: &[String], previous: &Ledger) -> Run {
    let lockfiles = security::changed_lockfiles(changed);
    let key = security::lockfiles_key(dir, &lockfiles);

    if let Some(reused) = previous
        .run(Kind::Deps)
        .filter(|run| !lockfiles.is_empty() && run.key == key)
    {
        return reused.clone();
    }

    security::deps(dir, base, &lockfiles)
}

/// Paths that differ from BASE (deleted ones too) + untracked files, repo-relative.
pub(crate) fn changed_files(dir: &Path, base: &str) -> Vec<String> {
    let lines = |args: &[&str]| -> Vec<String> {
        std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            .map_or_default(|output| String::from_utf8_lossy(&output.stdout).into_owned())
            .split(['\n', '\0'])
            .filter(|line| !line.is_empty())
            .map(String::from)
            .collect()
    };

    let mut changed = lines(&["diff", "--name-only", "--no-renames", "-z", base]);

    changed.extend(lines(&["ls-files", "--others", "--exclude-standard", "-z"]));
    changed.sort();
    changed.dedup();

    changed
}

#[cfg(test)]
#[path = "checks_turn_tests.rs"]
mod tests;
