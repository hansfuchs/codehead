//! After an agent turn that changed the worktree: checks run in the background, branch first, then the base.

use std::path::Path;
use std::time::Duration;

use super::ledger::{self, Ledger};
use super::{Config, Kind, Run, State, base, gate, run, security};
use crate::engine::store::Kind as StoreKind;

/// Causes a run keeps: the chat shows a few, the rest is in its output.
const CAUSES: usize = 50;

/// Threads with a check run under way in this process.
static RUNNING: crate::engine::runs::Runs = crate::engine::runs::Runs::new();

/// Thread ID's after-turn checks run now.
pub(crate) fn running(id: &str) -> bool {
    RUNNING.busy(id)
}

/// An agent turn ended in DIR: the checks run when the worktree moved since the ledger's last run.
pub(crate) fn after_turn(id: &str, dir: &Path) {
    let Some(tree) = crate::engine::edits::tree(dir) else {
        return;
    };
    if ledger::load(id).is_some_and(|ledger| ledger.tree == tree && ledger.at > 0) {
        return;
    }

    let (thread, dir) = (id.to_string(), dir.to_path_buf());
    let mut last = None;

    // a round per tree: a turn during a run, on a tree since, runs once more
    RUNNING.start(id, Vec::new(), move |_| {
        let Some(now) = crate::engine::edits::tree(&dir).filter(|now| last.as_ref() != Some(now)) else {
            return;
        };

        check_all(&thread, &dir, &now);
        last = Some(now);
    });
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

    let commands = confirmed.commands();

    log(id, commands.iter().map(|(kind, _)| *kind).collect(), Vec::new(), false);

    let mut runs: Vec<Run> = commands
        .into_iter()
        .map(|(kind, command)| command_run(dir, kind, &command, &confirmed, &changed))
        .collect();

    let ledger_runs = runs.clone();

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

    // a file changed during the runs: they checked a mix, 0 stamp
    let moved = crate::engine::edits::tree(dir).as_deref() != Some(tree);

    log(id, Vec::new(), runs_told(&ledger_runs, id), moved);

    if config.as_ref().is_some_and(Result::is_ok) && all_passed(&ledger_runs) && !moved {
        super::passed::record(tree, "checks.toml");
    }

    base_runs(id, dir, &base_commit, &confirmed);
    repro_run(id, dir, &base_commit, &confirmed, &changed);
    ledger::update(id, |ledger| ledger.running = 0);
}

/// What the chat tells of a round: the COMMANDS' runs and the red scanners of thread ID.
fn runs_told(commands: &[Run], id: &str) -> Vec<Run> {
    let scanners = ledger::load(id).unwrap_or_default().runs;
    let red = scanners
        .into_iter()
        .filter(|run| matches!(run.kind, Kind::Secrets | Kind::Deps) && run.state == State::Fail);

    commands.iter().cloned().chain(red).collect()
}

/// Logs a round's start (RUNNING) or end (RUNS): the chat draws the after-turn rows. 0 checks: 0 row.
fn log(id: &str, running: Vec<Kind>, runs: Vec<Run>, moved: bool) {
    if running.is_empty() && runs.is_empty() {
        return;
    }

    let kind = StoreKind::Checks {
        running,
        runs,
        moved,
        pid: std::process::id(),
    };
    let event = crate::engine::store::Event::new(None, kind);

    if crate::engine::store::append(id, &event).is_ok() {
        crate::infra::bus::changed();
    }
}

/// RUNS of the repo's commands: 1 at least, each passed.
fn all_passed(runs: &[Run]) -> bool {
    !runs.is_empty() && runs.iter().all(|run| run.state == State::Pass)
}

fn base_runs(id: &str, dir: &Path, commit: &str, config: &Config) {
    if config.commands().is_empty() {
        return;
    }

    let fresh = ledger::load(id).and_then(|ledger| ledger.base).is_some_and(|base| {
        let ran = base.runs.iter().map(|run| (run.kind, run.command.clone()));

        base.commit == commit && ran.eq(config.commands())
    });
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

/// Runs the branch's tests on the base's code, only when they pass on the branch: a red branch proves 0 fix.
fn repro_run(id: &str, dir: &Path, commit: &str, config: &Config, changed: &[String]) {
    let Some((kind, command)) = config.commands().into_iter().find(|(kind, _)| *kind == Kind::Test) else {
        return;
    };

    let tests: Vec<String> = changed.iter().filter(|path| gate::is_test(path)).cloned().collect();
    let ledger = ledger::load(id).unwrap_or_default();
    let green = ledger.run(Kind::Test).is_some_and(|run| run.state == State::Pass);
    if tests.is_empty() || !green {
        return;
    }

    let key = base::repro_key(dir, commit, &tests);
    if ledger.repro.is_some_and(|repro| repro.key == key) {
        return;
    }

    let run = base::repro(dir, commit, &tests, |worktree| {
        command_run(worktree, kind, &command, config, &[])
    })
    .unwrap_or_else(|error| Run::skipped(Kind::Test, format!("repro: {error}")));

    ledger::update(id, |ledger| ledger.repro = Some(Run { key, ..run }));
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
        skips: output.skips,
        skipped: output.skipped,
        causes: if red { causes_of(&output.text) } else { Vec::new() },
        ..Run::default()
    }
}

/// The causes of a red run's TEXT, at most `CAUSES`.
fn causes_of(text: &str) -> Vec<crate::domain::outcome::causes::Cause> {
    let mut causes = crate::domain::outcome::causes::causes(text);

    causes.truncate(CAUSES);
    causes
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
        crate::infra::git::stdout(dir, args)
            .unwrap_or_default()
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
