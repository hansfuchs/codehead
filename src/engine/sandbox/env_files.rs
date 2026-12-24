//! The `.env*` files a sandbox hides outside its checkouts; one git tracks with the same content is 0 secret.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Levels below a repo root the scan reads: a monorepo app's `.env` lies at `apps/<app>/`.
const REPO_DEPTH: usize = 3;

/// In ROOTS (`REPO_DEPTH` levels) and in HOME (its top level), less the files their repo tracks.
pub(super) fn env_files(roots: &[PathBuf], home: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();

    for root in roots {
        let mut in_root = Vec::new();

        scan(root, REPO_DEPTH, &mut in_root);

        let tracked = if in_root.is_empty() {
            HashMap::new()
        } else {
            tracked(root)
        };

        found.extend(in_root.into_iter().filter(|path| !is_tracked(path, root, &tracked)));
    }

    scan(home, 0, &mut found);

    found
}

/// TRACKED names PATH (in ROOT) with the content it has now: an agent can add the path to the index, not a hash of
/// content it never read.
fn is_tracked(path: &Path, root: &Path, tracked: &HashMap<PathBuf, String>) -> bool {
    let Some(known) = path.strip_prefix(root).ok().and_then(|rest| tracked.get(rest)) else {
        return false;
    };

    let file = path.display().to_string();

    crate::infra::git::line(root, &["hash-object", "--no-filters", "--", &file]).as_ref() == Some(known)
}

/// The `.env*` paths the index of CHECKOUT holds, each with its blob hash.
fn tracked(checkout: &Path) -> HashMap<PathBuf, String> {
    crate::infra::git::stdout(checkout, &["ls-files", "-s", "-z", "--", ":(glob)**/.env*"])
        .unwrap_or_default()
        .split('\0')
        .filter_map(|line| {
            let (entry, path) = line.split_once('\t')?;
            let hash = entry.split(' ').nth(1)?;

            Some((PathBuf::from(path), hash.to_string()))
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
