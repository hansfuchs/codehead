//! A thread on the default branch: 0 branch tells its work from the base. Its work is in the
//! base when a commit came after its start and 0 file that changed in its time is uncommitted.

use super::{Land, Path, counts_as_dirty, git};

/// After its last activity a thread's agents can still write files for this long (ms).
const SLACK_MS: u64 = 60_000;

/// What the last read of a checkout on the default branch found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct MainRead {
    /// Commit time of HEAD, unix ms.
    pub head: u64,
    /// Last change of each uncommitted file, unix ms.
    pub dirty: Vec<u64>,
}

impl MainRead {
    /// Read the checkout with top dir TOP.
    pub(super) fn of(top: &Path) -> MainRead {
        MainRead {
            head: head_time(top),
            dirty: dirty_times(top),
        }
    }

    /// The state of a thread on this checkout, started at CREATED, last active at ACTIVITY (unix
    /// ms). Landed: a commit since its start, 0 uncommitted file changed in its time. A file
    /// changed later is the work of another thread or of the owner.
    pub(super) fn land(&self, created: u64, activity: u64) -> Land {
        let own_time = created..=activity.max(created) + SLACK_MS;

        if self.head < created || self.dirty.iter().any(|changed| own_time.contains(changed)) {
            Land::Main
        } else {
            Land::Landed
        }
    }
}

/// Commit time of TOP's HEAD, unix ms (0: 0 commit).
fn head_time(top: &Path) -> u64 {
    let seconds: u64 = git(top, &["log", "-1", "--format=%ct"]).1.trim().parse().unwrap_or(0);

    seconds * 1000
}

/// Last change of each uncommitted / untracked file of the checkout with top dir TOP, unix ms.
pub(super) fn dirty_times(top: &Path) -> Vec<u64> {
    // as `dirty_count`: 0 index refresh; NUL ends each path (0 quotes), a rename as its 2 files
    let status = git(
        top,
        &[
            "--no-optional-locks",
            "status",
            "--porcelain",
            "--untracked-files=all",
            "--no-renames",
            "-z",
        ],
    )
    .1;

    status
        .split('\0')
        .filter(|entry| counts_as_dirty(entry))
        .filter_map(|entry| entry.get(3..))
        .map(|path| changed_at(&top.join(path)))
        .collect()
}

/// Last change of PATH, unix ms. A deleted file: of the 1st dir above it that exists (the delete
/// changed it).
fn changed_at(path: &Path) -> u64 {
    path.ancestors()
        .find_map(|at| std::fs::symlink_metadata(at).ok()?.modified().ok())
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_millis() as u64)
}

#[cfg(test)]
#[path = "landed_main_tests.rs"]
mod tests;
