//! After an agent's turn: the check on the lines its turn added, the fix in its files, the note.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

use super::{Finding, Mode, fix, linted, own_linters, scan};

/// Max. lines of a note in mode note.
const MAX_NOTE_LINES: usize = 20;

/// The check on the lines added from tree FROM to tree TO in the worktree DIR (`--relative`:
/// files below DIR only). Mode fix: the blank lines go into the files. The note for the agent;
/// None: 0 findings. Some in mode fix: files changed.
pub(crate) fn after_turn(dir: &Path, from: &str, to: &str, mode: Mode) -> Option<String> {
    if mode == Mode::Off || from == to {
        return None;
    }

    let args = ["diff", "-U0", "--no-renames", "--no-ext-diff", "--relative", from, to];
    let diff = crate::infra::git::run(dir, &args, None, None).ok()?;
    let linters = own_linters(dir);
    let mut found = Vec::new();

    for (path, added) in added_lines(&diff) {
        if let Some(findings) = file_findings(dir, &path, &added, &linters, mode) {
            found.push((path, findings));
        }
    }

    note(&found, mode)
}

/// The findings of PATH, written into the file in mode fix. None: 0 findings, a file the check
/// skips, a write that failed.
fn file_findings(
    dir: &Path,
    path: &str,
    added: &BTreeSet<usize>,
    linters: &[&str],
    mode: Mode,
) -> Option<Vec<Finding>> {
    if linted(path, linters) {
        return None;
    }

    // a regular file inside DIR only: 0 symlink followed out of the agent's worktree
    let text = crate::infra::agent_files::read_text(dir, path)?;
    let findings = scan(path, &text, |i| added.contains(&(i + 1)))?;
    if findings.is_empty() {
        return None;
    }

    if mode == Mode::Fix {
        crate::infra::agent_files::write_inside(dir, path, fix(&text, &findings).as_bytes()).ok()?;
    }

    Some(findings)
}

/// Per file of a `git diff -U0` output: its path, its added lines (new side, 1-based).
pub(super) fn added_lines(diff: &str) -> Vec<(String, BTreeSet<usize>)> {
    let mut files: Vec<(String, BTreeSet<usize>)> = Vec::new();

    for line in diff.lines() {
        if let Some(path) = line.strip_prefix("+++ b/") {
            files.push((path.to_string(), BTreeSet::new()));
        } else if line.starts_with("+++ ") {
            // deleted, or a quoted path (odd bytes in its name): 0 lines to judge
            files.push((String::new(), BTreeSet::new()));
        } else if let Some(hunk) = line.strip_prefix("@@ ")
            && let Some((_, added)) = files.last_mut()
        {
            added.extend(hunk_lines(hunk));
        }
    }

    files.retain(|(path, added)| !path.is_empty() && !added.is_empty());
    files
}

/// The new-side lines of hunk header HUNK (`-a,b +c,d @@`): c..c+d.
fn hunk_lines(hunk: &str) -> std::ops::Range<usize> {
    let Some(new) = hunk.split(' ').find_map(|side| side.strip_prefix('+')) else {
        return 0..0;
    };

    let mut numbers = new.split(',').map(|number| number.parse::<usize>().unwrap_or(0));
    let first = numbers.next().unwrap_or(0);
    let len = numbers.next().unwrap_or(1);

    first..first + len
}

fn note(found: &[(String, Vec<Finding>)], mode: Mode) -> Option<String> {
    let count: usize = found.iter().map(|(_, findings)| findings.len()).sum();
    if count == 0 {
        return None;
    }

    let plural = if count == 1 { "" } else { "s" };
    let rule = "Separate the steps of a function (setup, each multi-line block, the result) by 1 blank line. An early exit stays directly under the line that sets its variable.";

    if mode == Mode::Fix {
        let places: Vec<String> = found
            .iter()
            .map(|(path, findings)| format!("{path}:{}", fixed_at(findings)))
            .collect();

        return Some(format!(
            "[codehead] density: {count} blank line{plural} fixed in your added code: {}. {rule} Read a file again before you edit it.",
            places.join("; ")
        ));
    }

    let mut text = format!("[codehead] density: {count} blank line{plural} to fix in your added code:");

    for (path, finding) in found
        .iter()
        .flat_map(|(path, findings)| findings.iter().map(move |finding| (path, finding)))
        .take(MAX_NOTE_LINES)
    {
        let _ = write!(
            text,
            "\n- {path}:{}: blank line {}",
            finding.line + 1,
            finding.rule.about()
        );
    }

    if count > MAX_NOTE_LINES {
        let _ = write!(text, "\n- … {} more", count - MAX_NOTE_LINES);
    }

    Some(format!("{text}\n{rule}"))
}

/// The lines of the fixed places in the fixed file, 1-based: `12, 40` (an inserted blank line, a
/// guard whose blank line went).
fn fixed_at(findings: &[Finding]) -> String {
    let mut shift = 0_isize;
    let mut places = Vec::new();

    for finding in findings {
        let removed = finding.rule == super::rules::Rule::AboveGuard;

        shift += if removed { -1 } else { 1 };
        places.push((finding.line as isize + shift + isize::from(removed)).to_string());
    }

    places.join(", ")
}

#[cfg(test)]
#[path = "density_turn_tests.rs"]
mod tests;
