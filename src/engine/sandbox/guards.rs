//! What stays read only inside the places an agent writes: git hooks, the rules it is judged by, startup files.

use std::path::{Path, PathBuf};

use super::git::{git_guard, hooks_dirs, is_shared, submodule_guards};
use super::paths::{AUTOSTART, JUDGED, is_home};
use super::policy::{Inputs, others, peers, real, temp_dirs};

/// What in the checkouts and their git dirs runs a program or names a rule outside the sandbox: read only.
pub(super) fn repo_guards(inputs: &Inputs) -> Vec<PathBuf> {
    let mut protect = Vec::new();

    // the other worktrees' git dirs as a whole, or in reach of the agent only what runs or names a git dir
    let closed = peers(inputs).is_none();

    for dir in &inputs.git_dirs {
        protect.extend(["config", "hooks"].map(|name| dir.join(name)));
        protect.extend(super::worktrees::GUARDED.map(|name| dir.join(name)));
        protect.extend(closed.then(|| dir.join("worktrees")));
        protect.extend(submodule_guards(dir));
    }

    let shared: Vec<&PathBuf> = inputs.git_dirs.iter().filter(|dir| is_shared(dir)).collect();
    let main_checkout = inputs.checkouts.iter().any(|checkout| checkout.join(".git").is_dir());

    for common in shared {
        // the Changes view and the checks read `origin/*`, and a line in `packed-refs` moves `origin/main` as well
        protect.extend([
            common.join("refs/remotes"),
            common.join("packed-refs"),
            common.join(super::git::ALTERNATES),
            // the owner's lefthook runs these scripts: the host clones them
            common.join(crate::engine::lefthook_remotes::DIR),
        ]);

        // a `core.hooksPath` may name a dir in a written place (`.husky` of the main checkout, `~/.githooks`)
        protect.extend(hooks_dirs(&inputs.checkouts, common));

        // 0 checkout is the main one: the shared git dir's HEAD is the owner's (its branch)
        if !main_checkout {
            protect.push(common.join("HEAD"));
        }
    }

    // the rules the agent is judged by: only the host writes them (`thread checks` / `bench`), never the agent
    for checkout in &inputs.checkouts {
        protect.extend(checkout_guards(checkout));
    }

    protect
}

/// What in CHECKOUT names its git dir or judges the agent. Editor, harness and direnv files stay written.
pub(super) fn checkout_guards(checkout: &Path) -> Vec<PathBuf> {
    let mut protect = Vec::new();

    // a worktree's `.git` file (a dir: the main checkout's own git dir, written by git)
    if checkout.join(".git").is_file() {
        protect.push(checkout.join(".git"));
    }

    // the dir too: a renamed `.codehead` would leave its read-only files behind
    protect.push(checkout.join(".codehead"));
    protect.extend(JUDGED.map(|name| checkout.join(".codehead").join(name)));

    protect
}

/// What in the peer CHECKOUT stays read only. A tool's own worktree: its `.git` file only, `git reset` must pass.
pub(super) fn peer_guards(inputs: &Inputs, checkout: &Path) -> Vec<PathBuf> {
    let guards = checkout_guards(checkout);

    if !super::worktrees::scratch(checkout, &inputs.home, &temp_dirs()) {
        return guards;
    }

    guards
        .into_iter()
        .filter(|path| path.file_name().is_some_and(|name| name == ".git"))
        .collect()
}

/// What stays read only below DIR, a folder the owner lets the agent write: its git hooks, those of the repos in it.
pub(super) fn guards_below(inputs: &Inputs, dir: &Path) -> Vec<PathBuf> {
    let mut protect: Vec<PathBuf> = git_guard(dir).into_iter().collect();

    let Some(root) = real(dir) else {
        return protect;
    };

    if real(&inputs.home).is_some_and(|home| home.starts_with(&root)) {
        protect.extend(home_guards(inputs));
    }

    let below = others(inputs).into_iter().filter(|repo| repo.starts_with(&root));

    protect.extend(below.flat_map(|repo| git_guard(&repo)));

    protect
}

/// What `open` keeps read only in $HOME. A startup file inside a checkout of the thread stays written (in the diff).
pub(super) fn home_guards(inputs: &Inputs) -> Vec<PathBuf> {
    let others = others(inputs);
    let checkouts: Vec<PathBuf> = inputs
        .checkouts
        .iter()
        .filter(|dir| !is_home(dir, &inputs.home))
        .filter_map(|dir| real(dir))
        .collect();
    let in_checkout = |path: &Path| real(path).is_some_and(|path| checkouts.iter().any(|dir| path.starts_with(dir)));
    let mut protect: Vec<PathBuf> = AUTOSTART
        .iter()
        .map(|name| inputs.home.join(name))
        .filter(|path| !in_checkout(path))
        .collect();

    protect.extend(others.iter().flat_map(|repo| git_guard(repo)));

    protect
}
