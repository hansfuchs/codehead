//! The agent's own git hooks dir: `<common>/codehead-sandbox/hooks` per shared git dir of the
//! thread. A dev setup installs hooks (`lefthook install`, husky): the repo's hooks dir stays
//! read only (host-side git runs its hooks as the owner), the sandbox's git runs this one. Its
//! config names the dir; the sandbox's env includes the config (`GIT_CONFIG_COUNT`), host-side
//! git never reads it. Seeded with links to the repo's hooks: the agent's commits run the
//! owner's hooks (a secret scan) until a setup installs its own.
//!
//! The command scope beats a thread worktree's own `core.hooksPath` (`infra::branch_pin`): the
//! git shim keeps the worktree on its branch in the sandbox (`infra::pushlock`).

use std::path::{Path, PathBuf};

use crate::infra::sandbox::Policy;

/// The dir in a shared git dir: the sandbox's hooks and their config.
const DIR: &str = "codehead-sandbox";

/// POLICY with the sandbox's hooks dir of each repo of CHECKOUTS.
pub(super) fn attach(checkouts: &[PathBuf], policy: &mut Policy) {
    for checkout in checkouts {
        let Some(common) = common_dir(checkout) else {
            continue;
        };

        let repo = crate::infra::branch_pin::repo_hooks(checkout, &common);

        let Some(config) = seed(&common, &repo) else {
            continue;
        };

        let new: Vec<(String, String)> = includes(&common, &config)
            .into_iter()
            .filter(|pair| !policy.git_config.contains(pair))
            .collect();

        policy.git_config.extend(new);
    }
}

/// The shared git dir of CHECKOUT, its symlinks resolved (git matches `gitdir:` on both).
fn common_dir(checkout: &Path) -> Option<PathBuf> {
    let common = crate::infra::git::line(checkout, &["rev-parse", "--path-format=absolute", "--git-common-dir"])?;

    PathBuf::from(common).canonicalize().ok()
}

/// The sandbox config of COMMON, written; its hooks dir made, a link to each hook of REPO (the
/// repo's hooks dir) where the dir has 0 such hook yet. None: 0 dir made.
pub(super) fn seed(common: &Path, repo: &Path) -> Option<PathBuf> {
    let hooks = common.join(DIR).join("hooks");
    let config = common.join(DIR).join("config");
    let text = format!("[core]\n\thooksPath = \"{}\"\n", quoted(&hooks));

    std::fs::create_dir_all(&hooks).ok()?;

    if std::fs::read_to_string(&config).ok().as_deref() != Some(text.as_str()) {
        std::fs::write(&config, &text).ok()?;
    }

    let names = crate::infra::branch_pin::HOOKS.iter().chain(&["post-checkout"]);

    for name in names {
        let source = repo.join(name);
        let link = hooks.join(name);

        if link.symlink_metadata().is_err() && crate::infra::branch_pin::is_exec(&source) {
            let _ = std::os::unix::fs::symlink(&source, &link);
        }
    }

    Some(config)
}

/// The git config that includes CONFIG in the git dirs of COMMON: the main checkout's (COMMON
/// itself) and each linked worktree's (below it; `gitdir:<dir>/` matches only below).
pub(super) fn includes(common: &Path, config: &Path) -> [(String, String); 2] {
    let path = config.display().to_string();

    [
        (format!("includeIf.gitdir:{}.path", common.display()), path.clone()),
        (format!("includeIf.gitdir:{}/.path", common.display()), path),
    ]
}

/// PATH as a git config value in quotes.
fn quoted(path: &Path) -> String {
    path.display().to_string().replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(test)]
#[path = "sandbox_hooks_tests.rs"]
mod tests;
