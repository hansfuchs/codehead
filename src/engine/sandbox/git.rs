//! The git side of a sandbox (`policy`): a checkout's git dirs, the files in them that
//! run programs at the owner's next git call (config, hooks), made read only.

use std::path::{Path, PathBuf};

/// The config and hooks of each submodule's git dir in the git dir DIR (`modules/<name>`).
pub(super) fn submodule_guards(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir.join("modules")) else {
        return Vec::new();
    };

    entries
        .flatten()
        .flat_map(|entry| ["config", "hooks"].map(|name| entry.path().join(name)))
        .collect()
}

/// The git config and hooks of the repo at DIR: read only (a hook runs at the owner's next git
/// call, outside the sandbox).
pub(super) fn git_guard(dir: &Path) -> Vec<PathBuf> {
    let git = dir.join(".git");

    if !git.is_dir() {
        return Vec::new();
    }

    ["config", "hooks"].map(|name| git.join(name)).to_vec()
}

/// The git dirs of the checkout DIR: the shared one and its own (a worktree's).
pub(crate) fn git_dirs(dir: &Path) -> Vec<PathBuf> {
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

/// The object stores git also reads for a repo: one the agent named would let host-side push
/// and fetch read a hidden repo's objects.
pub(super) const ALTERNATES: &str = "objects/info/alternates";

/// What a protect rule must find in each git dir of DIRS: a missing path gets 0 read-only
/// bind, so the agent could make it. In the shared one a `hooks` dir (a hook runs at the
/// owner's next git call), a `refs/remotes` dir (an `origin/HEAD` it made moves the review's
/// base), a `packed-refs` file (the same refs, packed) and a `commondir` of `.` (itself: one
/// the agent wrote would point host-side git at its own config); an empty `config.worktree`
/// in each (with `extensions.worktreeConfig`, which `infra::branch_pin` turns on, it is config
/// that names programs); the hooks dir a `core.hooksPath` names for each of CHECKOUTS (`.husky`).
pub(super) fn ensure_guarded(dirs: &[PathBuf], checkouts: &[PathBuf]) {
    for dir in dirs.iter().filter(|dir| is_shared(dir)) {
        let hooks = checkouts
            .iter()
            .map(|checkout| crate::infra::branch_pin::repo_hooks(checkout, dir));
        let _ = std::fs::write(dir.join("commondir"), ".\n");

        let remotes = dir.join(crate::engine::lefthook_remotes::DIR);

        for made in [dir.join("hooks"), dir.join("refs/remotes"), remotes]
            .into_iter()
            .chain(hooks)
        {
            let _ = std::fs::create_dir_all(made);
        }

        // an empty file: git reads it as 0 packed refs
        for file in [ALTERNATES, "packed-refs"]
            .map(|name| dir.join(name))
            .into_iter()
            .filter(|file| !file.exists())
        {
            let _ = std::fs::write(file, "");
        }
    }

    for dir in dirs {
        let worktree_config = dir.join("config.worktree");

        if !worktree_config.exists() {
            let _ = std::fs::write(worktree_config, "");
        }
    }
}

/// The git dir DIR is a shared one: 0 `commondir`, or one of `.` (`ensure_guarded`).
pub(super) fn is_shared(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("commondir")).map_or(true, |common| common.trim() == ".")
}

/// The hooks dir host-side git runs for each of CHECKOUTS (COMMON: the shared git dir), and its
/// parent when that lies in a checkout: husky's `.husky/_` runs `.husky/<hook>`. Never COMMON
/// itself (the default `.git/hooks`): git writes its own dir, its programs are guarded one by one.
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

    // a hooks dir the checkout tracks (`.githooks`, husky's `.husky`) is the owner's setup:
    // written, the diff shows it and the Changes view ranks it critical. An untracked 1
    // (husky's generated `.husky/_`) stays read only: 0 diff shows a change there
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
