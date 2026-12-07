//! The linked worktrees of the thread's repos (`policy`): write access to a repo covers them.
//! The agent runs `git worktree add` and writes every worktree checkout of that repo. What
//! names a program or another git dir in each worktree's own git dir stays read only.
//!
//! A worktree the agent makes after the sandbox started gets 0 guard (0 path to bind yet): its
//! git dir is the agent's, like a repo it makes in a checkout or in temp. Host-side git runs
//! there only once the checkout joins a thread, with the guards of `infra::git`.

use std::path::{Path, PathBuf};

/// 1 linked worktree: its own git dir (`<common>/worktrees/<name>`) and its checkout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Linked {
    pub git_dir: PathBuf,
    pub checkout: PathBuf,
}

/// What stays read only in a linked worktree's own git dir: its config (with
/// `extensions.worktreeConfig` it names programs), its hooks dir and pinned branch
/// (`infra::branch_pin`), and what names the shared git dir and the checkout.
pub(super) const GUARDED: [&str; 5] = [
    "config.worktree",
    "codehead-hooks",
    "codehead-branch",
    "commondir",
    "gitdir",
];

/// Dirs of $HOME a tool keeps its own worktrees in (local CI's slots in
/// `~/.cache/doinstruct-local-ci`): 0 person opens a harness, an editor or a shell there.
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

/// The linked worktrees of the shared git dir COMMON, by the file system only: each
/// `worktrees/<name>/gitdir` names its checkout's `.git` file. A stale one (`stale`) is left
/// out.
pub(super) fn linked(common: &Path) -> Vec<Linked> {
    let Ok(entries) = std::fs::read_dir(common.join("worktrees")) else {
        return Vec::new();
    };

    entries
        .flatten()
        .filter_map(|entry| {
            let git_dir = entry.path();
            let pointer = std::fs::read_to_string(git_dir.join("gitdir")).ok()?;
            let pointer = Path::new(pointer.trim());
            let checkout = pointer.parent()?.to_path_buf();

            (!stale(&git_dir, pointer)).then_some(Linked { git_dir, checkout })
        })
        .collect()
}

/// The worktree git dir DIR is one `git worktree prune` deletes: its checkout's `.git`
/// file (POINTER) is gone and 0 `locked` file keeps it. A guard there would fail the prune
/// (local CI's slot setup), and it guards 0 checkout: host-side git never runs there.
fn stale(dir: &Path, pointer: &Path) -> bool {
    !pointer.exists() && !dir.join("locked").exists()
}

/// The worktrees of LINKED outside OWN (the thread's git dirs): the other threads' and the
/// owner's.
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

/// The reach into PEERS: their checkouts written, each guarded as the thread's own
/// (`CHECKOUT_GUARDS`) with `GUARDED` in its git dir; ROOTS written, for the checkout of a new
/// worktree (another repo's worktrees there, same repo name: read only). OWN: the thread's
/// checkouts.
pub(super) fn reach(
    peers: &[Linked],
    roots: Vec<PathBuf>,
    own: &[PathBuf],
    checkout_guards: &dyn Fn(&Path) -> Vec<PathBuf>,
) -> Reach {
    let checkouts: Vec<PathBuf> = peers.iter().map(|peer| peer.checkout.clone()).collect();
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

/// The linked worktrees of the shared git dirs in `GIT_DIRS`, ready for their guards: a rule
/// needs its path (an empty `config.worktree` in each), a new worktree's checkout a written
/// dir (codehead's worktrees dir of each repo of CHECKOUTS).
pub(super) fn ready(git_dirs: &[PathBuf], checkouts: &[PathBuf]) -> Vec<Linked> {
    let found: Vec<Linked> = git_dirs
        .iter()
        .filter(|dir| super::git::is_shared(dir))
        .flat_map(|common| linked(common))
        .collect();
    let own: Vec<PathBuf> = found.iter().map(|worktree| worktree.git_dir.clone()).collect();

    super::git::ensure_guarded(&own, &[]);

    for repo in checkouts
        .iter()
        .filter_map(|dir| crate::domain::threads::repo_root(dir))
    {
        let _ = std::fs::create_dir_all(crate::domain::threads::worktrees_dir(&repo));
    }

    found
}

/// The dirs in ROOT (codehead's worktrees dir of a repo name) outside KNOWN: the worktrees of
/// another repo with the same name. Read only inside the written ROOT.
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
