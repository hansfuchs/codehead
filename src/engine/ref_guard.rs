//! The branches, tags and replace refs of a thread's repo: the owner hears when an agent's turn
//! moved one of other work. The sandbox lets an agent write its shared git dir (its commits land
//! there), so it can move any branch: `main` at its own commit, and a thread started from `main`
//! would start from the agent's code. The host notes the refs (and the branches the thread's
//! checkouts are on: its own) when a turn starts; at its end each ref of other work that moved is
//! named with the command that puts it back. Other work: tags, replace refs, the default branch,
//! a branch checked out in a worktree of another open thread or of 0 thread. A branch the turn
//! checked out in a new checkout of the thread is its own; a branch of an archived thread or of
//! 0 checkout is 0 one's work. 0 automatic put-back: the owner may have moved it (a commit in the
//! main checkout while the agent worked). Scripts codehead runs as the owner never come from a
//! branch (`store::Thread::base_commit`).

use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::engine::store::{MovedRef, Thread};

/// Branches and tags of a repo: ref name → object.
pub(crate) type Refs = BTreeMap<String, String>;

/// The branches and tags of the repo of DIR. None: 0 repo there.
pub(crate) fn snapshot(dir: &Path) -> Option<Refs> {
    let out = crate::infra::git::stdout(
        dir,
        &[
            "for-each-ref",
            "--format=%(refname) %(objectname)",
            "refs/heads",
            "refs/tags",
            "refs/replace",
        ],
    )?;

    Some(
        out.lines()
            .filter_map(|line| line.split_once(' '))
            .map(|(name, object)| (name.to_string(), object.to_string()))
            .collect(),
    )
}

/// The thread's own branches (it commits there): each checkout's branch in the thread record,
/// else the one it is on now. Never HEAD when the record names one: the agent writes HEAD
/// (`git symbolic-ref HEAD refs/heads/main` would make `main` its own).
pub(crate) fn own_branches(checkouts: &[crate::engine::store::Checkout]) -> Vec<String> {
    checkouts
        .iter()
        .filter_map(|checkout| match &checkout.branch {
            Some(branch) => Some(format!("refs/heads/{branch}")),
            None => crate::infra::git::line(Path::new(&checkout.dir), &["symbolic-ref", "-q", "HEAD"]),
        })
        .collect()
}

/// The thread at the end of a turn: MINE, its checkouts now; THREADS, every thread record (read
/// once, only for a moved branch checked out elsewhere).
pub(crate) struct Mine<'threads> {
    pub dirs: Vec<PathBuf>,
    pub threads: &'threads dyn Fn() -> Vec<Thread>,
}

/// The refs of other work of DIR's repo that moved, went or (replace refs) came since BEFORE,
/// never OWN (the thread's branches at the turn start).
pub(crate) fn report(dir: &Path, before: &Refs, own: &[String], mine: &Mine<'_>) -> Vec<MovedRef> {
    let Some(now) = snapshot(dir) else {
        return Vec::new();
    };

    let work = Work::of(dir, mine);

    let mut refs: Vec<MovedRef> = moved(before, &now, own)
        .into_iter()
        .filter_map(|(name, object)| {
            Some(MovedRef {
                whose: work.whose(&name)?,
                after: now.get(&name).cloned(),
                name,
                before: object,
            })
        })
        .collect();

    refs.extend(
        now.iter()
            .filter(|(name, _)| name.starts_with("refs/replace/") && !before.contains_key(*name))
            .map(|(name, object)| MovedRef {
                name: name.clone(),
                before: String::new(),
                after: Some(object.clone()),
                whose: "replace ref".into(),
            }),
    );
    refs
}

/// The refs of BEFORE that NOW has elsewhere or 0 more, but OWN: (ref, its object in BEFORE).
pub(crate) fn moved(before: &Refs, now: &Refs, own: &[String]) -> Vec<(String, String)> {
    before
        .iter()
        .filter(|(name, object)| !own.contains(name) && now.get(*name) != Some(object))
        .map(|(name, object)| (name.clone(), object.clone()))
        .collect()
}

/// Whose work the refs of a repo are.
struct Work<'threads> {
    default: Vec<String>,
    /// (worktree dir, the branch it is on)
    checked_out: Vec<(PathBuf, String)>,
    mine: Vec<PathBuf>,
    threads: &'threads dyn Fn() -> Vec<Thread>,
    read: OnceCell<Vec<Thread>>,
}

impl<'threads> Work<'threads> {
    fn of(dir: &Path, mine: &Mine<'threads>) -> Self {
        Work {
            default: default_branches(dir),
            checked_out: checked_out(dir),
            mine: mine.dirs.iter().map(|dir| canonical(dir)).collect(),
            threads: mine.threads,
            read: OnceCell::new(),
        }
    }

    /// Whose work ref NAME is (`MovedRef::whose`). None: the thread's own or 0 one's.
    fn whose(&self, name: &str) -> Option<String> {
        if name.starts_with("refs/tags/") {
            return Some("tag".into());
        }

        if name.starts_with("refs/replace/") {
            return Some("replace ref".into());
        }

        if self.default.iter().any(|branch| branch == name) {
            return Some("default branch".into());
        }

        // a new checkout of the thread on it: the thread's own
        if self
            .checked_out
            .iter()
            .any(|(dir, branch)| branch == name && self.mine.contains(dir))
        {
            return None;
        }

        self.checked_out
            .iter()
            .filter(|(_, branch)| branch == name)
            .find_map(|(dir, _)| self.owner_of(dir))
    }

    /// Whose work worktree DIR is: an open thread's, else 0 thread's. None: an archived
    /// thread's.
    fn owner_of(&self, dir: &Path) -> Option<String> {
        let threads = self.read.get_or_init(|| (self.threads)());

        let thread = threads.iter().find(|thread| {
            thread
                .all_checkouts()
                .iter()
                .any(|checkout| canonical(Path::new(&checkout.dir)) == dir)
        });

        match thread {
            Some(thread) if thread.state == "archived" => None,
            Some(thread) => Some(format!("thread \"{}\"", thread.title)),
            None => Some(format!("checked out in {}", crate::infra::paths::tilde(dir))),
        }
    }
}

/// The default branch of DIR's repo (`origin/HEAD`), else `main` and `master`.
fn default_branches(dir: &Path) -> Vec<String> {
    let remote = crate::infra::git::line(dir, &["symbolic-ref", "-q", "refs/remotes/origin/HEAD"]);

    match remote
        .as_deref()
        .and_then(|name| name.strip_prefix("refs/remotes/origin/"))
    {
        Some(branch) => vec![format!("refs/heads/{branch}")],
        None => vec!["refs/heads/main".into(), "refs/heads/master".into()],
    }
}

/// The worktrees of DIR's repo that are on a branch: (dir, branch).
fn checked_out(dir: &Path) -> Vec<(PathBuf, String)> {
    let listed = crate::infra::git::stdout(dir, &["worktree", "list", "--porcelain"]).unwrap_or_default();
    let mut found = Vec::new();
    let mut at = None;

    for line in listed.lines() {
        if let Some(path) = line.strip_prefix("worktree ") {
            at = Some(canonical(Path::new(path)));
        } else if let (Some(branch), Some(path)) = (line.strip_prefix("branch "), &at) {
            found.push((path.clone(), branch.to_string()));
        }
    }

    found
}

fn canonical(dir: &Path) -> PathBuf {
    dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf())
}

#[cfg(test)]
#[path = "ref_guard_tests.rs"]
mod tests;
