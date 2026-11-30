//! Trees whose checks passed: `<data dir>/checked/<tree>`, its text the source (`just check`,
//! `checks.toml`). A tree id names its content in every repo: an equal tree passes again, so
//! `> ship` and the pre-push hook (`codehead --checked <tree>`) skip it. Host file: 0 agent writes
//! there.

use std::path::PathBuf;
use std::time::Duration;

/// A stamp older than this goes at the next record: 0 push waits that long.
const KEEP: Duration = Duration::from_hours(30 * 24);

fn dir() -> PathBuf {
    crate::engine::data_dir().join("checked")
}

/// TREE is a git object id (40 or 64 hex chars): never a path out of `dir`.
fn is_tree(tree: &str) -> bool {
    matches!(tree.len(), 40 | 64) && tree.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// The checks of SOURCE passed on TREE.
pub(crate) fn record(tree: &str, source: &str) {
    if !is_tree(tree) || std::fs::create_dir_all(dir()).is_err() {
        return;
    }

    prune();
    let _ = crate::engine::write_atomic(&dir().join(tree), source.as_bytes());
}

/// What passed on TREE (None: 0 stamp).
pub(crate) fn source(tree: &str) -> Option<String> {
    if !is_tree(tree) {
        return None;
    }

    // host file: the data dir, its name a checked tree id
    std::fs::read_to_string(dir().join(tree)).ok()
}

fn prune() {
    let Ok(entries) = std::fs::read_dir(dir()) else {
        return;
    };

    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age > KEEP);

        if old {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// `codehead --checked <tree>`: the source and exit 0 when TREE passed, else exit 1.
pub(crate) fn main(tree: &str) -> ! {
    let Some(source) = source(tree) else {
        std::process::exit(1);
    };

    println!("{source}");
    std::process::exit(0)
}

#[cfg(test)]
#[path = "checks_passed_tests.rs"]
mod tests;
