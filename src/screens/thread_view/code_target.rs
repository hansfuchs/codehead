//! Where a thread's code tab opens first: the file the thread changed.

use std::path::{Path, PathBuf};

/// The first file changed in checkout DIR since BASE, at its first changed line; else its first
/// new file. None: 0 change, or 0 git.
pub(super) fn first_change(dir: &Path, base: &str) -> Option<(PathBuf, u32)> {
    let diff = crate::infra::git::stdout(dir, &["diff", "--unified=0", "--no-color", "--no-ext-diff", base, "--"]);
    if let Some(at) = diff.as_deref().and_then(first_hunk) {
        return Some(at);
    }

    let untracked = crate::infra::git::stdout(dir, &["ls-files", "--others", "--exclude-standard"])?;

    untracked.lines().next().map(|file| (PathBuf::from(file), 1))
}

/// The file and new-side line of DIFF's first hunk (`git diff --unified=0`); deleted files skipped.
// shortcut: paths git quotes (spaces, non-ASCII) are skipped; unquote them once such a repo shows up.
fn first_hunk(diff: &str) -> Option<(PathBuf, u32)> {
    let mut file = None;

    for line in diff.lines() {
        if line.starts_with("+++ ") {
            file = line.strip_prefix("+++ b/").map(PathBuf::from);
            continue;
        }

        let (Some(path), Some(hunk)) = (&file, line.strip_prefix("@@ ")) else {
            continue;
        };

        let start = hunk.split(' ').nth(1)?.strip_prefix('+')?.split(',').next()?;

        return Some((path.clone(), start.parse::<u32>().ok()?.max(1)));
    }

    None
}

#[cfg(test)]
#[path = "thread_view_code_target_tests.rs"]
mod tests;
