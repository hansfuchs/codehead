//! A thread on the default branch: 0 branch tells its work from the base. Its own files (the
//! edit tools of its log, else the record `engine::edits::own_paths`) and its own commits (the
//! ones codehead made for it) decide: 0 file, 0 commit → 0 code; 1 file uncommitted → on main;
//! all committed, 1 in a commit since its start (or 1 own commit) → landed once those commits are
//! pushed, until then in the local base; all back as they
//! were → 0 code. Its files unknown (only shell commands wrote): landed only with an own commit,
//! never on the commit of another thread or of the owner.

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
    /// The commits on HEAD that are not pushed (ids; 0 remote: none).
    pub unpushed: HashSet<String>,
}

/// A commit on HEAD since a thread's start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Commit {
    /// Commit time, unix ms.
    pub at: u64,
    pub oid: String,
    /// Its files, from the top dir.
    pub files: HashSet<String>,
}

/// A thread on a checkout on the default branch.
pub(super) struct MainThread<'a> {
    /// Start, last activity: unix ms.
    pub created: u64,
    pub activity: u64,
    /// The files its agents changed (None: unknown).
    pub own: Option<&'a BTreeSet<String>>,
    /// The commits codehead made for it (ids).
    pub commits: &'a [String],
}

impl MainRead {
    /// Read the checkout with top dir TOP.
    pub(super) fn of(top: &Path) -> MainRead {
        let (head, oid) = head_commit(top);

        MainRead {
            head,
            oid,
            dirty: dirty_files(top),
            unpushed: super::unpushed_commits(top),
        }
    }

    /// The state of THREAD on this checkout, and when its work landed (the time of the last
    /// commit with it, unix ms; 0: not landed). COMMITTED: the commits since its start (read
    /// only when its answer counts).
    pub(super) fn land(&self, thread: &MainThread, committed: impl FnOnce() -> Vec<Commit>) -> (Land, u64) {
        let Some(own) = thread.own else {
            return self.land_of_unknown_files(thread, committed);
        };
        if own.is_empty() && thread.commits.is_empty() {
            return (Land::NoCode, 0);
        }

        if self.head < thread.created || self.dirty.iter().any(|(path, _)| own.contains(path)) {
            return (Land::Main, 0);
        }

        let landed = self.landed(&committed(), |commit| {
            thread.commits.contains(&commit.oid) || commit.files.iter().any(|path| own.contains(path))
        });

        landed.unwrap_or((Land::NoCode, 0))
    }

    /// The state the OWN ones of COMMITS give, the time of the last one. None: 0 own commit.
    fn landed(&self, commits: &[Commit], own: impl Fn(&Commit) -> bool) -> Option<(Land, u64)> {
        let own: Vec<&Commit> = commits.iter().filter(|commit| own(commit)).collect();
        let at = own.iter().map(|commit| commit.at).max()?;

        let land = match own.iter().filter(|commit| self.unpushed.contains(&commit.oid)).count() {
            0 => Land::Landed,
            unpushed => Land::LocalBase(unpushed),
        };

        Some((land, at))
    }

    /// The state of a thread whose files are unknown. Landed: an own commit since its start, 0
    /// uncommitted file changed in its time (a file changed later is the work of another thread
    /// or of the owner). The commit of someone else says 0 about its work: on main.
    fn land_of_unknown_files(&self, thread: &MainThread, committed: impl FnOnce() -> Vec<Commit>) -> (Land, u64) {
        let own_time = thread.created..=thread.activity.max(thread.created) + SLACK_MS;
        let open = self.head < thread.created || self.dirty.iter().any(|(_, changed)| own_time.contains(changed));
        if open || thread.commits.is_empty() {
            return (Land::Main, 0);
        }

        self.landed(&committed(), |commit| thread.commits.contains(&commit.oid))
            .unwrap_or((Land::Main, 0))
    }
}

/// The commits on TOP's HEAD since SINCE (unix ms), each with its files.
pub(super) fn committed_since(top: &Path, since: u64) -> Vec<Commit> {
    let after = format!("--since=@{}", since / 1000);

    // \x01 opens each commit: 0 path holds it
    git(
        top,
        &[
            "log",
            &after,
            "--format=%x01%ct %H",
            "--name-only",
            "--no-renames",
            "-z",
            "HEAD",
        ],
    )
    .1
    .split('\u{1}')
    .filter_map(commit_of)
    .collect()
}

/// 1 commit of `committed_since`'s output: `<time> <id>`, then its files.
fn commit_of(text: &str) -> Option<Commit> {
    let mut parts = text.split(['\0', '\n']).filter(|part| !part.is_empty());
    let (seconds, oid) = parts.next()?.split_once(' ')?;

    Some(Commit {
        at: seconds.parse::<u64>().ok()? * 1000,
        oid: oid.to_string(),
        files: parts.map(String::from).collect(),
    })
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
        .filter(|entry| counts_as_dirty(top, entry))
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
