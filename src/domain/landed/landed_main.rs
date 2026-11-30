//! A thread on the default branch: 0 branch tells its work from the base. With a record of the
//! files its agents changed (`engine::edits::own_paths`): 0 file → 0 code; 1 of them
//! uncommitted → on main; all committed, 1 in a commit since its start → landed; all back as
//! they were → 0 code. 0 record (edits off, an older thread): its work is in the base when a
//! commit came after its start and 0 file that changed in its time is uncommitted.

use std::collections::{BTreeSet, HashSet};

use super::{Land, Path, counts_as_dirty, git};

/// After its last activity a thread's agents can still write files for this long (ms).
const SLACK_MS: u64 = 60_000;

/// What the last read of a checkout on the default branch found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct MainRead {
    /// Commit time of HEAD, unix ms.
    pub head: u64,
    /// HEAD's commit id (key of the committed files per thread).
    pub oid: String,
    /// Each uncommitted file: its path from the top dir, its last change (unix ms).
    pub dirty: Vec<(String, u64)>,
}

/// A thread on a checkout on the default branch.
pub(super) struct MainThread<'a> {
    /// Start, last activity: unix ms.
    pub created: u64,
    pub activity: u64,
    /// The files its agents changed (None: 0 record).
    pub own: Option<&'a BTreeSet<String>>,
}

impl MainRead {
    /// Read the checkout with top dir TOP.
    pub(super) fn of(top: &Path) -> MainRead {
        let (head, oid) = head_commit(top);

        MainRead {
            head,
            oid,
            dirty: dirty_files(top),
        }
    }

    /// The state of THREAD on this checkout. COMMITTED: the files of the commits since its
    /// start (read only when its answer counts).
    pub(super) fn land(&self, thread: &MainThread, committed: impl FnOnce() -> HashSet<String>) -> Land {
        let Some(own) = thread.own else {
            return self.land_by_time(thread.created, thread.activity);
        };

        if own.is_empty() {
            return Land::NoCode;
        }

        if self.head < thread.created || self.dirty.iter().any(|(path, _)| own.contains(path)) {
            return Land::Main;
        }

        if committed().iter().any(|path| own.contains(path)) {
            Land::Landed
        } else {
            Land::NoCode
        }
    }

    /// The state of a thread with 0 record of its files, started at CREATED, last active at
    /// ACTIVITY (unix ms). Landed: a commit since its start, 0 uncommitted file changed in its
    /// time. A file changed later is the work of another thread or of the owner.
    fn land_by_time(&self, created: u64, activity: u64) -> Land {
        let own_time = created..=activity.max(created) + SLACK_MS;

        if self.head < created || self.dirty.iter().any(|(_, changed)| own_time.contains(changed)) {
            Land::Main
        } else {
            Land::Landed
        }
    }
}

/// The files of the commits on TOP's HEAD since SINCE (unix ms), from the top dir.
pub(super) fn committed_since(top: &Path, since: u64) -> HashSet<String> {
    let after = format!("--since=@{}", since / 1000);

    git(
        top,
        &["log", &after, "--format=", "--name-only", "--no-renames", "-z", "HEAD"],
    )
    .1
    .split(['\0', '\n'])
    .filter(|path| !path.is_empty())
    .map(String::from)
    .collect()
}

/// Commit time of TOP's HEAD (unix ms) and its id. 0, "": 0 commit.
fn head_commit(top: &Path) -> (u64, String) {
    let output = git(top, &["log", "-1", "--format=%ct %H"]).1;
    let (seconds, oid) = output.trim().split_once(' ').unwrap_or_default();

    (seconds.parse::<u64>().unwrap_or(0) * 1000, oid.to_string())
}

/// Each uncommitted / untracked file of the checkout with top dir TOP: its path, its last change
/// (unix ms).
pub(super) fn dirty_files(top: &Path) -> Vec<(String, u64)> {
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
        .map(|path| (path.to_string(), changed_at(&top.join(path))))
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
