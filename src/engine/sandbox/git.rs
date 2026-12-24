//! The git side of a sandbox: a checkout's git dirs, with the files that run programs made read only.

use std::path::{Path, PathBuf};

use crate::infra::agent_files::write_inside;

/// The config, hooks and `commondir` of each submodule's git dir in the git dir DIR.
// shortcut: submodules there at the start only, re-guard after an approved `git submodule add` once agents add them often
pub(super) fn submodule_guards(dir: &Path) -> Vec<PathBuf> {
    submodules(dir)
        .iter()
        .flat_map(|module| ["config", "hooks", "commondir"].map(|name| module.join(name)))
        .collect()
}

/// The git dirs below `modules/` of DIR: a name with a `/` lies deeper, a submodule's own submodules too.
fn submodules(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut open = vec![dir.join("modules")];

    while let Some(at) = open.pop() {
        let (repos, folders): (Vec<PathBuf>, Vec<PathBuf>) = std::fs::read_dir(at)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .map(|entry| entry.path())
            .partition(|path| path.join("HEAD").is_file());

        open.extend(folders);
        open.extend(repos.iter().map(|repo| repo.join("modules")));
        found.extend(repos);
    }

    found
}

/// The `.git` file CHECKOUT finds names a git dir that points back: an agent's file could name any repo's.
fn honest(checkout: &Path) -> bool {
    let Some(marker) = checkout
        .ancestors()
        .map(|dir| dir.join(".git"))
        .find(|marker| marker.exists())
    else {
        return true;
    };
    if marker.is_dir() {
        return true;
    }

    let Some(git_dir) = pointed(&marker) else { return false };

    super::worktrees::checkout_of(&git_dir).is_some() || submodule_of(&git_dir, &marker)
}

/// The git dir the `.git` file MARKER names.
pub(super) fn pointed(marker: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(marker).ok()?;
    let named = text.trim().strip_prefix("gitdir:")?.trim();

    marker.parent()?.join(named).canonicalize().ok()
}

/// `GIT_DIR` is a submodule's whose `core.worktree` is the dir of MARKER.
fn submodule_of(git_dir: &Path, marker: &Path) -> bool {
    let config = git_dir.join("config").display().to_string();
    let named = crate::infra::git::line(git_dir, &["config", "--file", &config, "core.worktree"]);
    let named = named.and_then(|named| git_dir.join(named).canonicalize().ok());

    named.is_some() && named == marker.parent().and_then(|dir| dir.canonicalize().ok())
}

/// The main checkout of the repo that holds DIR. None: 0 repo, or DIR's `.git` file is a forged one.
pub(super) fn repo_root(dir: &Path) -> Option<PathBuf> {
    honest(dir).then(|| crate::domain::threads::repo_root(dir)).flatten()
}

/// Read only: a hook runs at the owner's next git call, outside the sandbox.
pub(super) fn git_guard(dir: &Path) -> Vec<PathBuf> {
    let git = dir.join(".git");
    if !git.is_dir() {
        return Vec::new();
    }

    ["config", "hooks"].map(|name| git.join(name)).to_vec()
}

/// The git dirs of the checkout DIR: the shared one and its own (a worktree's).
pub(crate) fn git_dirs(dir: &Path) -> Vec<PathBuf> {
    if !honest(dir) {
        return Vec::new();
    }

    let out = crate::infra::git::stdout(
        dir,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-common-dir",
            "--absolute-git-dir",
        ],
    )
    .unwrap_or_default();
    let mut dirs: Vec<PathBuf> = out.lines().map(PathBuf::from).collect();

    dirs.dedup();

    dirs
}

/// The object stores git also reads: one the agent named would let host-side git read a hidden repo's objects.
pub(super) const ALTERNATES: &str = "objects/info/alternates";

/// Makes the paths a protect rule must find: a missing path gets 0 read-only bind, so the agent could make it.
pub(super) fn ensure_guarded(dirs: &[PathBuf], checkouts: &[PathBuf]) {
    for dir in dirs.iter().filter(|dir| is_shared(dir)) {
        let hooks = checkouts
            .iter()
            .map(|checkout| crate::infra::branch_pin::repo_hooks(checkout, dir));
        let _ = write_inside(dir, "commondir", b".\n");

        // a missing `commondir` or hooks dir: the agent could make one
        for module in submodules(dir) {
            let _ = write_inside(&module, "commondir", b".\n");
            let _ = std::fs::create_dir_all(module.join("hooks"));
        }

        let remotes = dir.join(crate::engine::lefthook_remotes::DIR);

        for made in [dir.join("hooks"), dir.join("refs/remotes"), remotes]
            .into_iter()
            .chain(hooks)
        {
            let _ = std::fs::create_dir_all(made);
        }

        // an empty file: git reads it as 0 packed refs
        for name in [ALTERNATES, "packed-refs"] {
            make_empty(dir, name);
        }
    }

    for dir in dirs {
        make_empty(dir, "config.worktree");
    }
}

/// The file NAME in the git dir DIR, once 0 such file is there. A dangling link goes: a write would follow it.
fn make_empty(dir: &Path, name: &str) {
    if !dir.join(name).exists() {
        let _ = write_inside(dir, name, b"");
    }
}

/// The git dir DIR is a shared one: 0 `commondir`, or one of `.` (`ensure_guarded`).
pub(super) fn is_shared(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("commondir")).map_or(true, |common| common.trim() == ".")
}

/// With the parent in a checkout: `.husky/_` runs `.husky/<hook>`. Never COMMON itself: git writes its own dir.
pub(super) fn hooks_dirs(checkouts: &[PathBuf], common: &Path) -> Vec<PathBuf> {
    let inside = |dir: &Path| {
        checkouts
            .iter()
            .any(|checkout| dir.starts_with(checkout) && dir != checkout)
    };

    let hooks: Vec<PathBuf> = checkouts
        .iter()
        .map(|checkout| crate::infra::branch_pin::repo_hooks(checkout, common))
        .collect();
    let parents: Vec<PathBuf> = hooks
        .iter()
        .filter_map(|dir| dir.parent())
        .filter(|parent| inside(parent) && *parent != common)
        .map(Path::to_path_buf)
        .collect();

    // a tracked hooks dir is the owner's setup: written, as the diff shows it; an untracked one stays read only
    hooks
        .into_iter()
        .chain(parents)
        .filter(|dir| !(inside(dir) && tracked(dir)))
        .collect()
}

/// DIR holds files git tracks.
fn tracked(dir: &Path) -> bool {
    crate::infra::git::stdout(dir, &["ls-files", "-z", "--", "."]).is_some_and(|out| !out.is_empty())
}
