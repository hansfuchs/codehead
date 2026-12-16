//! "commit thread" / "commit all" (changes view): codehead commits, the agents spend 0 turns on it. The repo's check runs (only its
//! failures go to the agent), every change is staged, the side model drafts the message from the
//! staged diff plus the thread's why (the owner's requests, the agents' `change:` lines since the
//! last commit). The changes view shows the message; the owner edits it and commits.

use std::fmt::Write as _;
use std::path::Path;

use crate::domain::ship_status::{self, End, Step};
use crate::engine::store::{self, Kind};

/// A ship check's deadline.
const CHECK_MAX: std::time::Duration = std::time::Duration::from_mins(30);
/// Max. chars of a failed check's digest (the agent gets it as its message).
const DIGEST_MAX: usize = 4000;

/// A check's output kept for the digest, at most.
const OUTPUT_KEEP: usize = 1 << 20;
/// Last lines of a failed check's output kept in its digest (the summary line sits there).
const TAIL_LINES: usize = 15;
/// Max. chars of the thread's why in the message prompt.
const INTENT_MAX: usize = 6000;

/// What 1 ship commits on a checkout that other open threads share.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    /// Only the files of the shipping thread (and the owner's): the others' stay uncommitted.
    Thread,
    /// Every change: first 1 commit per other thread that wrote some.
    All,
}

/// What `prepare` found.
#[derive(Debug, PartialEq)]
pub(crate) enum Prepared {
    /// Checks passed (or 0 check), the thread's changes staged: the drafted message, the staged
    /// lines outside tests (`staged_lines`), the commits made for other threads on the checkout.
    Message {
        message: String,
        lines: Lines,
        others: usize,
    },
    /// Checks passed, every change went to commits for other threads: 0 left for this one.
    Committed { others: usize },
    /// The check failed: its command, its failures only.
    Failed { command: String, digest: String },
}

/// The repo's check command in DIR: `just check` when the justfile has a `check` recipe.
pub(crate) fn check_command(dir: &Path) -> Option<Vec<String>> {
    let justfile = ["justfile", "Justfile", ".justfile"]
        .iter()
        .find_map(|name| std::fs::read_to_string(dir.join(name)).ok())?;

    justfile
        .lines()
        .any(|line| line.starts_with("check:") || line.starts_with("check "))
        .then(|| vec!["just".to_string(), "check".to_string()])
}

/// The failures of a check's OUTPUT: error / failure lines with their next line, then the
/// output's tail. Max. `DIGEST_MAX` chars. A passed test (`… ok`) never counts, whatever its name
/// says: it would push the failed one out.
pub(crate) fn digest(output: &str) -> String {
    let lines: Vec<&str> = output.lines().collect();
    let mut kept: Vec<usize> = Vec::new();

    for (i, line) in lines.iter().enumerate() {
        let lower = line.to_lowercase();

        let passed = lower.ends_with("... ok");
        let failure = ["error", "failed", "panicked", "fail:", "warning:"]
            .iter()
            .any(|word| lower.contains(word));

        if failure && !passed {
            kept.extend([i, i + 1]);
        }
    }

    kept.extend(lines.len().saturating_sub(TAIL_LINES)..lines.len());
    kept.sort_unstable();
    kept.dedup();

    let text = kept
        .into_iter()
        .filter_map(|i| lines.get(i))
        .copied()
        .collect::<Vec<_>>()
        .join("\n");

    text.chars().take(DIGEST_MAX).collect()
}

/// The thread's why since SINCE (unix ms): the owner's messages and the agents' `change:` lines.
pub(crate) fn intent(id: &str, since: u64) -> String {
    let mut text = String::new();

    for event in store::events(id).into_iter().filter(|event| event.ts >= since) {
        match &event.kind {
            Kind::Prompt { from, text: prompt, .. } if from == "owner" => {
                let _ = writeln!(text, "- owner: {}", first_lines(prompt, 6));
            }
            Kind::Text { text: reply } => append_change_lines(reply, &mut text),
            _ => {}
        }
    }

    let cut = text.len().saturating_sub(INTENT_MAX);
    let cut = (cut..=text.len())
        .find(|&i| text.is_char_boundary(i))
        .unwrap_or_default();

    text[cut..].to_string()
}

/// The `change:` lines of an agent's REPLY into TEXT.
fn append_change_lines(reply: &str, text: &mut String) {
    for line in reply.lines().filter_map(|line| line.trim().strip_prefix("change:")) {
        let _ = writeln!(text, "- change: {}", line.trim());
    }
}

fn first_lines(text: &str, max: usize) -> String {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .take(max)
        .collect::<Vec<_>>()
        .join(" / ")
}

/// The time (unix ms) of DIR's last commit (0: none).
pub(crate) fn last_commit_ms(dir: &Path) -> u64 {
    crate::domain::changes::git(dir, &["log", "-1", "--format=%ct"])
        .ok()
        .and_then(|secs| secs.trim().parse::<u64>().ok())
        .map_or(0, |secs| secs * 1000)
}

/// Run the check, stage everything, draft the message (blocking: minutes on a big check). Each
/// step and the check's output go to `ship_status` (ID's ship row).
pub(crate) fn prepare(dir: &Path, id: &str, scope: Scope) -> Result<Prepared, String> {
    let prepared = run_steps(dir, id, scope);

    let end = match &prepared {
        Ok(Prepared::Message { message, .. }) => End::Drafted(message.clone()),
        Ok(Prepared::Committed { others }) => End::Committed(*others),
        Ok(Prepared::Failed { .. }) => End::CheckFailed,
        Err(error) => End::Broke(error.clone()),
    };

    ship_status::end(id, end);
    prepared
}

fn run_steps(dir: &Path, id: &str, scope: Scope) -> Result<Prepared, String> {
    if let Some(command) = check_command(dir)
        && let Some(failed) = check_once(dir, id, &command, || run_check(dir, id, &command))?
    {
        return Ok(failed);
    }

    ship_status::step(id, Step::Stage);
    let since = last_commit_ms(dir);
    let (others, own) = stage_split(dir, id, since, scope)?;
    if own == 0 && others > 0 {
        return Ok(Prepared::Committed { others });
    }

    if own == 0 {
        return Err("0 changes of this thread · \"commit all\" (changes view) commits the other threads' files".into());
    }

    ship_status::step(id, Step::Draft);
    let message = draft(dir, id, since)?;

    Ok(Prepared::Message {
        message,
        lines: staged_lines(dir),
        others,
    })
}

/// The message for the staged changes of DIR: the side model, from thread ID's why since SINCE.
fn draft(dir: &Path, id: &str, since: u64) -> Result<String, String> {
    let message = crate::domain::changes::draft_message(id, dir, &intent(id, since))?;
    if message.trim().is_empty() {
        return Err("the side model answered 0 text".into());
    }

    Ok(message)
}

/// On a checkout that other open threads share: SCOPE all: 1 commit per other thread that wrote
/// uncommitted files (`ship_split`); then only thread ID's files staged. Else every change
/// staged. The commits made, the files staged for ID.
fn stage_split(dir: &Path, id: &str, since: u64, scope: Scope) -> Result<(usize, usize), String> {
    let groups = crate::domain::ship_split::top_dir(dir).map(|top| (crate::domain::ship_split::groups(&top, id), top));

    let Some((groups, top)) = groups.filter(|(groups, _)| groups.len() > 1) else {
        // `:/`: the whole checkout, as a bare `add -A`
        let excludes = crate::infra::stray_paths::sandbox_mount_excludes(dir);
        let mut args = vec!["add", "-A"];

        if !excludes.is_empty() {
            args.extend(["--", ":/"]);
            args.extend(excludes.iter().map(String::as_str));
        }

        crate::domain::changes::git(dir, &args)?;
        return Ok((0, 1));
    };
    let Some((own, others)) = groups.split_last() else {
        return Ok((0, 0));
    };

    let others = if scope == Scope::All { others } else { &[] };

    for group in others {
        crate::domain::ship_split::stage(&top, &group.files)?;
        let message = draft(dir, &group.id, since)?;

        crate::domain::changes::commit(dir, &message)?;
        crate::domain::landed::own_commit(&group.id, dir);
        let title = store::load(&group.id).map_or_else(|| group.id.clone(), |thread| thread.title);
        let subject = message.lines().next().unwrap_or_default();

        ship_status::output(id, &format!("committed for {title}: {subject}"));
    }

    crate::domain::ship_split::stage(&top, &own.files)?;

    Ok((others.len(), own.files.len()))
}

/// The check COMMAND in DIR through RUN, skipped when the tree passed before: this check, or
/// every command of `checks.toml` after an agent turn (`checks::passed`). The tree holds the
/// justfile and `checks.toml`: a changed recipe runs again. A pass on a tree that stayed the same
/// through the run stamps it. Some: the failures.
fn check_once(
    dir: &Path,
    id: &str,
    command: &[String],
    run: impl FnOnce() -> Result<(bool, String), String>,
) -> Result<Option<Prepared>, String> {
    let before = crate::engine::edits::tree(dir);

    if let Some(source) = before.as_deref().and_then(crate::engine::checks::passed_source) {
        ship_status::output(id, &format!("check skipped: this exact tree passed `{source}` before"));
        return Ok(None);
    }

    let (passed, output) = run()?;
    if !passed {
        return Ok(Some(Prepared::Failed {
            command: command.join(" "),
            digest: digest(&output),
        }));
    }

    if let Some(tree) = before.filter(|before| crate::engine::edits::tree(dir).as_ref() == Some(before)) {
        crate::engine::checks::record_passed(&tree, &command.join(" "));
    }

    Ok(None)
}

/// Lines a ship adds and removes outside tests: the size the owner reviews. A guard that adds
/// lines should take an older one out (`+120 −40`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Lines {
    pub added: u64,
    pub removed: u64,
}

/// The staged lines of DIR outside test files (`*_tests.rs`, `tests/`, `test_*`, `*.test.*`,
/// `*_test.*`, `*.spec.*`).
pub(crate) fn staged_lines(dir: &Path) -> Lines {
    let numstat =
        crate::infra::git::stdout(dir, &["diff", "--cached", "--numstat", "--no-renames"]).unwrap_or_default();

    numstat
        .lines()
        .filter_map(|row| {
            let mut fields = row.split('\t');
            let (added, removed, path) = (fields.next()?, fields.next()?, fields.next()?);

            (!crate::engine::checks::is_test(path)).then(|| (added.parse().unwrap_or(0), removed.parse().unwrap_or(0)))
        })
        .fold(Lines::default(), |sum, (added, removed): (u64, u64)| Lines {
            added: sum.added + added,
            removed: sum.removed + removed,
        })
}

/// COMMAND in DIR, stdout + stderr line by line into ID's ship row, in the OS sandbox of the
/// checks (the agent wrote the worktree's justfile), at most `CHECK_MAX`. Normal priority: the
/// owner waits on it. True: it passed; its
/// output.
fn run_check(dir: &Path, id: &str, command: &[String]) -> Result<(bool, String), String> {
    let mut sandboxed = crate::engine::checks::foreground(dir, &command[0]);
    let row = id.to_string();

    sandboxed.args(&command[1..]);
    let (exit, _, output) =
        crate::infra::process::run_lines(sandboxed, CHECK_MAX, move |reader| stream_lines(reader, &row))
            .map_err(|error| format!("{}: {error}", command.join(" ")))?;

    Ok((exit == Some(0), output))
}

/// READER's lines into ship row ID as they come (bytes: a non-UTF-8 line never ends it).
fn stream_lines(reader: std::io::PipeReader, id: &str) -> String {
    crate::infra::process::tail_lines(reader, OUTPUT_KEEP, |line| {
        ship_status::output(id, line.trim_end_matches('\n'));
    })
}

/// The message for the agent after a failed check: the failures, the ask to fix them.
pub(crate) fn failure_message(command: &str, digest: &str) -> String {
    format!(
        "[codehead ship] `{command}` failed. Fix the cause, run `{command}` again, then end your turn: codehead commits.\nFailures (filtered):\n```text\n{digest}\n```"
    )
}

#[cfg(test)]
#[path = "ship_tests.rs"]
mod tests;
