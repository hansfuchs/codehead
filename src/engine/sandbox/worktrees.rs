//! The linked worktrees of the thread's repos: write access to a repo covers them, less what names a program there.

use std::path::{Path, PathBuf};

/// 1 linked worktree: its own git dir (`<common>/worktrees/<name>`) and its checkout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Linked {
    pub git_dir: PathBuf,
    /// None: gone (a locked worktree on an absent drive), or a pointer to a dir that is no checkout of this git dir.
    pub checkout: Option<PathBuf>,
}

/// What stays read only in a linked worktree's git dir: it names programs, the branch, the git dir or the checkout.
pub(super) const GUARDED: [&str; 5] = [
    "config.worktree",
    "codehead-hooks",
    "codehead-branch",
    "commondir",
    "gitdir",
];

/// Dirs of $HOME a tool keeps its own worktrees in: 0 person opens a harness, an editor or a shell there.
const SCRATCH: [&str; 1] = [".cache"];

/// CHECKOUT is a tool's own worktree: under HOME's `SCRATCH` dirs or in TEMP.
pub(super) fn scratch(checkout: &Path, home: &Path, temp: &[PathBuf]) -> bool {
    let checkout = real(checkout);
    let home = real(home);

    SCRATCH
        .iter()
        .map(|name| home.join(name))
        .chain(temp.iter().map(|dir| real(dir)))
        .any(|dir| checkout.starts_with(dir))
}

/// The linked worktrees of the shared git dir COMMON, by the file system only. A stale one is left out.
pub(super) fn linked(common: &Path) -> Vec<Linked> {
    let Ok(entries) = std::fs::read_dir(common.join("worktrees")) else {
        return Vec::new();
    };

    entries
        .flatten()
        .filter_map(|entry| {
            let git_dir = entry.path();
            let pointer = pointer(&git_dir)?;
            let checkout = checkout_of(&git_dir);

            (!stale(&git_dir, &pointer)).then_some(Linked { git_dir, checkout })
        })
        .collect()
}

/// The `.git` file the worktree's `GIT_DIR` names (a relative one: from `GIT_DIR`).
fn pointer(git_dir: &Path) -> Option<PathBuf> {
    let named = std::fs::read_to_string(git_dir.join("gitdir")).ok()?;

    Some(git_dir.join(named.trim()))
}

/// The checkout of the worktree's `GIT_DIR`, only when its `.git` file names `GIT_DIR` back.
///
/// `worktrees/` is written by agents: a forged `gitdir` could name $HOME or another repo, writable from then on.
pub(super) fn checkout_of(git_dir: &Path) -> Option<PathBuf> {
    let checkout = pointer(git_dir)?.parent()?.canonicalize().ok()?;
    let marker = checkout.join(".git");
    let file = marker.symlink_metadata().is_ok_and(|meta| meta.is_file());

    (file && super::git::pointed(&marker) == git_dir.canonicalize().ok()).then_some(checkout)
}

/// `git worktree prune` deletes DIR (POINTER is gone, 0 `locked` file): a guard there would fail the prune.
fn stale(dir: &Path, pointer: &Path) -> bool {
    !pointer.exists() && !dir.join("locked").exists()
}

/// The worktrees of LINKED outside OWN (the thread's git dirs): the other threads' and the owner's.
pub(super) fn peers(linked: &[Linked], own: &[PathBuf]) -> Vec<Linked> {
    let own: Vec<PathBuf> = own.iter().map(|dir| real(dir)).collect();

    linked
        .iter()
        .filter(|worktree| !own.contains(&real(&worktree.git_dir)))
        .cloned()
        .collect()
}

/// What write access to a repo adds for its worktrees.
pub(super) struct Reach {
    pub write: Vec<PathBuf>,
    pub protect: Vec<PathBuf>,
}

/// The reach into PEERS: their checkouts and ROOTS written, another repo's worktrees in ROOTS read only.
pub(super) fn reach(
    peers: &[Linked],
    roots: Vec<PathBuf>,
    own: &[PathBuf],
    checkout_guards: &dyn Fn(&Path) -> Vec<PathBuf>,
) -> Reach {
    let checkouts: Vec<PathBuf> = peers.iter().filter_map(|peer| peer.checkout.clone()).collect();
    let known: Vec<PathBuf> = checkouts.iter().chain(own).cloned().collect();
    let mut protect: Vec<PathBuf> = peers
        .iter()
        .flat_map(|peer| GUARDED.map(|name| peer.git_dir.join(name)))
        .collect();

    protect.extend(checkouts.iter().flat_map(|checkout| checkout_guards(checkout)));
    protect.extend(roots.iter().flat_map(|root| foreign(root, &known)));

    Reach {
        write: checkouts.into_iter().chain(roots).collect(),
        protect,
    }
}

/// The linked worktrees of `GIT_DIRS`, ready for their guards: a rule needs its path, so missing ones are made.
pub(super) fn ready(git_dirs: &[PathBuf], checkouts: &[PathBuf]) -> Vec<Linked> {
    let found: Vec<Linked> = git_dirs
        .iter()
        .filter(|dir| super::git::is_shared(dir))
        .flat_map(|common| linked(common))
        .collect();
    let own: Vec<PathBuf> = found.iter().map(|worktree| worktree.git_dir.clone()).collect();

    super::git::ensure_guarded(&own, &[]);

    for repo in checkouts.iter().filter_map(|dir| super::git::repo_root(dir)) {
        let _ = std::fs::create_dir_all(crate::domain::threads::worktrees_dir(&repo));
    }

    found
}

/// The dirs in ROOT outside KNOWN: worktrees of another repo with the same name, read only inside the written ROOT.
pub(super) fn foreign(root: &Path, known: &[PathBuf]) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };

    let known: Vec<PathBuf> = known.iter().map(|dir| real(dir)).collect();

    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir() && !known.contains(&real(path)))
        .collect()
}

/// PATH with its symlinks resolved; itself when 0 such path.
fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(test)]
#[path = "sandbox_worktrees_tests.rs"]
mod tests;
