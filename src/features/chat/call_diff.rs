//! What the edit tools say they changed: the hunks of a thread without kept patches.

use std::path::Path;

use super::Call;
use crate::domain::changes::{DLine, FileDiff, Hunk, Kind, Status};

/// Old lines × new lines up to which an edit gets a line diff (above: all removed, all added).
const MAX_CELLS: usize = 40_000;

/// The files CALLS changed, the hunks of 1 file together. A failed call changed nothing.
pub(super) fn files(calls: &[Call]) -> Vec<FileDiff> {
    let mut files: Vec<FileDiff> = Vec::new();
    let worked = |call: &&Call| !matches!(call.output, Some((false, _)));

    for file in calls.iter().filter(worked).filter_map(file_diff) {
        if let Some(known) = files.iter_mut().find(|known| known.path == file.path) {
            known.hunks.extend(file.hunks);
            known.seal();
        } else {
            files.push(file);
        }
    }

    files
}

/// The change of CALL: 1 hunk per edit, a written file as added lines.
pub(super) fn file_diff(call: &Call) -> Option<FileDiff> {
    let path = [call.text("file_path"), call.text("notebook_path")].concat();
    let text = |value: &serde_json::Value, key: &str| value[key].as_str().map(String::from);
    let mut file = FileDiff::new(from_checkout(&path));

    let edit = |value: &serde_json::Value| {
        Some(Hunk {
            lines: line_diff(&text(value, "old_string")?, &text(value, "new_string")?),
            ..Hunk::default()
        })
    };

    let added = |key: &str| {
        Some(Hunk {
            lines: line_diff("", &text(&call.input, key)?),
            ..Hunk::default()
        })
    };

    match call.name.as_str() {
        "Edit" => file.hunks.extend(edit(&call.input)),
        "MultiEdit" => file
            .hunks
            .extend(call.input["edits"].as_array()?.iter().filter_map(edit)),
        "NotebookEdit" => file.hunks.extend(added("new_source")),
        "Write" => {
            file.status = Status::New;
            file.hunks.extend(added("content"));
        }
        _ => return None,
    }

    file.seal();

    (!file.path.is_empty() && !file.hunks.is_empty()).then_some(file)
}

/// PATH from the top of the checkout, one outside of it as it is.
pub(super) fn from_checkout(path: &str) -> String {
    std::env::current_dir()
        .ok()
        .and_then(|dir| Some(Path::new(path).strip_prefix(dir).ok()?.to_string_lossy().into_owned()))
        .unwrap_or_else(|| path.to_string())
}

/// OLD → NEW as diff lines: the lines both hold stay context.
fn line_diff(old: &str, new: &str) -> Vec<DLine> {
    let (old, new): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());

    let line = |kind: Kind, text: &str| DLine {
        kind,
        old: None,
        new: None,
        text: text.replace('\t', "    "),
    };

    if old.len() * new.len() > MAX_CELLS {
        let removed = old.iter().map(|text| line(Kind::Del, text));

        return removed.chain(new.iter().map(|text| line(Kind::Add, text))).collect();
    }

    let common = common_lengths(&old, &new);
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::new();

    while i < old.len() || j < new.len() {
        if i < old.len() && j < new.len() && old[i] == new[j] {
            out.push(line(Kind::Ctx, old[i]));
            i += 1;
            j += 1;
        } else if i < old.len() && (j == new.len() || common[i + 1][j] >= common[i][j + 1]) {
            out.push(line(Kind::Del, old[i]));
            i += 1;
        } else {
            out.push(line(Kind::Add, new[j]));
            j += 1;
        }
    }

    out
}

/// Per (i, j): the lines `old[i..]` and `new[j..]` share in order (their longest common run).
fn common_lengths(old: &[&str], new: &[&str]) -> Vec<Vec<u32>> {
    let mut common = vec![vec![0u32; new.len() + 1]; old.len() + 1];

    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            let skipped = common[i + 1][j].max(common[i][j + 1]);

            let same = u32::from(old[i] == new[j]) * (common[i + 1][j + 1] + 1);

            common[i][j] = same.max(skipped);
        }
    }

    common
}

#[cfg(test)]
#[path = "chat_call_diff_tests.rs"]
mod tests;
