//! The bench's branch checkouts: 1 per thread, its build inside (0.8 to 1.6 GB for a cargo repo;
//! 19 kept checkouts held 17 GB). They go with their thread (archive, delete) and after a day
//! without a bench run.

use super::{Path, client, drop_worktree, store};

/// A branch checkout unused this long goes: its next bench run builds it again (minutes).
const UNUSED: std::time::Duration = std::time::Duration::from_hours(24);

/// Thread ID's branch checkouts out.
pub(crate) fn drop_bench_checkouts(id: &str) {
    for (owner, dir) in crate::engine::bench::branch_checkouts() {
        if owner == id {
            drop_checkout(&dir);
        }
    }
}

/// The checkouts of gone or archived threads, and the ones unused for [`UNUSED`], out.
pub(crate) fn sweep_bench_checkouts() {
    sweep(crate::engine::bench::branch_checkouts());
}

/// The stale ones of CHECKOUTS (thread id, dir) out.
fn sweep(checkouts: Vec<(String, std::path::PathBuf)>) {
    for (id, dir) in checkouts {
        if stale(&id, &dir) {
            drop_checkout(&dir);
        }
    }
}

fn stale(id: &str, dir: &Path) -> bool {
    let Some(thread) = store::load(id) else {
        return true;
    };

    if thread.state == "archived" || thread.state == "deleted" {
        return true;
    }

    let unused = std::fs::metadata(dir)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|at| at.elapsed().ok())
        .is_some_and(|age| age > UNUSED);

    // a live host can start a bench run any moment: its checkout stays
    unused && !client::alive(id)
}

/// DIR out (1 rename to the trash, git forgets it). Its repo: the git dir its `.git` file names.
fn drop_checkout(dir: &Path) {
    let common = std::fs::read_to_string(dir.join(".git"))
        .ok()
        .and_then(|text| text.strip_prefix("gitdir:").map(|rel| dir.join(rel.trim())))
        .and_then(|admin| admin.parent()?.parent().map(Path::to_path_buf));

    let Some(common) = common else {
        // 0 git link (a checkout cut short): only its files
        let _ = std::fs::remove_dir_all(dir);

        return;
    };

    if let Err(error) = drop_worktree(&common, dir) {
        crate::engine::trace(&format!("bench checkout {}: {error}", dir.display()));
    }
}

#[cfg(test)]
#[path = "threads_bench_checkouts_tests.rs"]
mod tests;
