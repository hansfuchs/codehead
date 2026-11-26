//! `> ship`: codehead commits, the agents spend 0 turns on it. The repo's check runs (only its
//! failures go to the agent), every change is staged, the side model drafts the message from the
//! staged diff plus the thread's why (the owner's requests, the agents' `change:` lines since the
//! last commit). The changes view shows the message; the owner edits it and commits.

use std::fmt::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::engine::store::{self, Kind};

/// Max. chars of a failed check's digest (the agent gets it as its message).
const DIGEST_MAX: usize = 4000;
/// Last lines of a failed check's output kept in its digest (the summary line sits there).
const TAIL_LINES: usize = 15;
/// Max. chars of the thread's why in the message prompt.
const INTENT_MAX: usize = 6000;

/// What `prepare` found.
#[derive(Debug, PartialEq)]
pub(crate) enum Prepared {
    /// Checks passed (or 0 check), every change staged: the drafted message.
    Message(String),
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
/// output's tail. Max. `DIGEST_MAX` chars.
pub(crate) fn digest(output: &str) -> String {
    let lines: Vec<&str> = output.lines().collect();
    let mut kept: Vec<usize> = Vec::new();

    for (i, line) in lines.iter().enumerate() {
        let lower = line.to_lowercase();

        if ["error", "failed", "panicked", "fail:", "warning:"]
            .iter()
            .any(|word| lower.contains(word))
        {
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

/// Run the check, stage everything, draft the message (blocking: minutes on a big check).
pub(crate) fn prepare(dir: &Path, id: &str, model: &str) -> Result<Prepared, String> {
    if let Some(command) = check_command(dir) {
        let out = Command::new(&command[0])
            .args(&command[1..])
            .current_dir(dir)
            .stdin(Stdio::null())
            .output()
            .map_err(|error| format!("{}: {error}", command.join(" ")))?;

        if !out.status.success() {
            let output = format!(
                "{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );

            return Ok(Prepared::Failed {
                command: command.join(" "),
                digest: digest(&output),
            });
        }
    }

    crate::domain::changes::git(dir, &["add", "-A"])?;
    let why = intent(id, last_commit_ms(dir));

    crate::domain::changes::draft_message(dir, model, &why).map(Prepared::Message)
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
