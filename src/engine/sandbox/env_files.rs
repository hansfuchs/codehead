//! The `.env*` files a sandbox hides outside its checkouts (`policy::hidden`): in the main
//! checkouts of the thread's repos, in their other worktrees, in $HOME. A `.env*` file the
//! thread's own checkout tracks (`.env.example`, `apps/app/.env.test`) lies in the repo's
//! history: 0 secret, and a tool's worktree (local CI's `git reset --hard`) must write it.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Levels below a repo root the scan reads: a monorepo app's `.env` lies at `apps/<app>/`.
const REPO_DEPTH: usize = 3;

/// The `.env*` files in ROOTS (`REPO_DEPTH` levels) and in HOME (its top level), less the
/// paths OWN (the thread's checkouts) track.
pub(super) fn env_files(roots: &[PathBuf], home: &Path, own: &[PathBuf]) -> Vec<PathBuf> {
    let tracked = tracked(own);
    let mut found = Vec::new();

    for root in roots {
        let mut in_root = Vec::new();

        scan(root, REPO_DEPTH, &mut in_root);
        found.extend(in_root.into_iter().filter(|path| !is_tracked(path, root, &tracked)));
    }

    scan(home, 0, &mut found);

    found
}

/// PATH (in ROOT) has a path TRACKED names.
fn is_tracked(path: &Path, root: &Path, tracked: &HashSet<PathBuf>) -> bool {
    path.strip_prefix(root).is_ok_and(|rest| tracked.contains(rest))
}

/// The `.env*` paths CHECKOUTS track, relative to their roots.
fn tracked(checkouts: &[PathBuf]) -> HashSet<PathBuf> {
    checkouts
        .iter()
        .filter_map(|checkout| crate::infra::git::stdout(checkout, &["ls-files", "-z", "--", ":(glob)**/.env*"]))
        .flat_map(|listed| {
            listed
                .split('\0')
                .filter(|line| !line.is_empty())
                .map(PathBuf::from)
                .collect::<Vec<_>>()
        })
        .collect()
}

/// `.env*` files in DIR and DEPTH levels below it (0 `.git`, `node_modules`, `target`).
fn scan(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(kind) = entry.file_type() else { continue };

        if kind.is_file() && name.starts_with(".env") {
            found.push(entry.path());
        } else if kind.is_dir() && depth > 0 && !matches!(name.as_str(), ".git" | "node_modules" | "target") {
            scan(&entry.path(), depth - 1, found);
        }
    }
}

#[cfg(test)]
#[path = "sandbox_env_files_tests.rs"]
mod tests;
