//! The agent's own git hooks dir: a setup installs its hooks here, the repo's hooks dir stays read only.

use std::path::{Path, PathBuf};

use crate::infra::agent_files::{inside, read_text, write_inside};
use crate::infra::branch_pin;
use crate::infra::sandbox::Policy;

/// The dir in a shared git dir: the sandbox's hooks and their config.
const DIR: &str = "codehead-sandbox";

/// POLICY with the sandbox's hooks dir of each repo of CHECKOUTS.
pub(super) fn attach(checkouts: &[PathBuf], policy: &mut Policy) {
    for checkout in checkouts {
        let Some(common) = common_dir(checkout) else {
            continue;
        };

        let repo = branch_pin::repo_hooks(checkout, &common);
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
    super::git::repo_root(checkout)?;

    let common = crate::infra::git::line(checkout, &["rev-parse", "--path-format=absolute", "--git-common-dir"])?;

    PathBuf::from(common).canonicalize().ok()
}

/// Writes the sandbox config of COMMON and a call of each hook of REPO its hooks dir lacks. None: 0 dir made.
pub(super) fn seed(common: &Path, repo: &Path) -> Option<PathBuf> {
    let hooks = common.join(DIR).join("hooks");
    let config = common.join(DIR).join("config");
    let text = format!("[core]\n\thooksPath = \"{}\"\n", quoted(&hooks));

    // the agent writes this dir: a link it planted here would lead the host's write out of COMMON
    let (hooks_rel, config_rel) = (format!("{DIR}/hooks/any"), format!("{DIR}/config"));

    inside(common, &hooks_rel)?;
    std::fs::create_dir_all(&hooks).ok()?;
    inside(common, &hooks_rel)?;

    if read_text(common, &config_rel).as_deref() != Some(text.as_str()) {
        write_inside(common, &config_rel, text.as_bytes()).ok()?;
    }

    let names = branch_pin::HOOKS.iter().chain(&["post-checkout"]);

    for name in names {
        let source = repo.join(name);
        let own = hooks.join(name);

        // the links of an earlier version ran the hook with the wrong `$0`
        if std::fs::read_link(&own).is_ok_and(|target| target == source) {
            let _ = std::fs::remove_file(&own);
        }

        if branch_pin::is_exec(&source) {
            let _ = branch_pin::write_hook(&own, &format!("#!/bin/sh\n{}", branch_pin::chained(&source)));
        }
    }

    Some(config)
}

/// Includes CONFIG for the main checkout (COMMON) and its linked worktrees: `gitdir:<dir>/` matches only below.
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
