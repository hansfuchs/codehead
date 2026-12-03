use super::*;
use crate::infra::fixture::{sh, temp_dir};

/// A repo with a `pre-commit` hook that prints `repo`, and a linked worktree `wt`.
fn repo(tag: &str) -> PathBuf {
    let root = temp_dir(tag).canonicalize().expect("temp");

    sh(
        &root,
        "git init -q main && cd main && git commit -q --allow-empty -m 1 \
         && printf '#!/bin/sh\\necho repo\\n' > .git/hooks/pre-commit && chmod +x .git/hooks/pre-commit \
         && git worktree add -q ../wt",
    );
    root
}

/// The output of the `pre-commit` hook git runs in DIR with POLICY's git config.
fn pre_commit(dir: &Path, policy: &Policy) -> String {
    let out = std::process::Command::new("git")
        .args(["hook", "run", "pre-commit"])
        .current_dir(dir)
        .env_remove("GIT_CONFIG_PARAMETERS")
        .envs(crate::infra::sandbox::git_config_env(&policy.git_config, 0))
        .output()
        .expect("git");

    // git sends a hook's stdout to stderr
    String::from_utf8_lossy(&out.stderr).trim().to_string()
}

/// Seeded with links to the repo's hooks: the sandbox's commits run the owner's hooks.
#[test]
fn the_sandbox_hooks_dir_starts_with_the_repos_hooks() {
    let root = repo("hooks-seed");
    let mut policy = Policy::default();

    attach(&[root.join("main")], &mut policy);

    assert_eq!(pre_commit(&root.join("main"), &policy), "repo");
    assert_eq!(pre_commit(&root.join("wt"), &policy), "repo");
}

/// A setup's own hooks (`lefthook install`) land in the sandbox's dir: the sandbox's git runs
/// them in the main checkout and the worktrees, host-side git still runs the repo's.
#[test]
fn installed_hooks_run_in_the_sandbox_only() {
    let root = repo("hooks-own");
    let mut policy = Policy::default();

    attach(&[root.join("wt")], &mut policy);

    let installed = root.join("main/.git/codehead-sandbox/hooks/pre-commit");

    std::fs::remove_file(&installed).expect("link");
    sh(
        &root,
        "printf '#!/bin/sh\\necho sandbox\\n' > main/.git/codehead-sandbox/hooks/pre-commit",
    );
    sh(&root, "chmod +x main/.git/codehead-sandbox/hooks/pre-commit");

    let ran = [root.join("main"), root.join("wt")].map(|dir| pre_commit(&dir, &policy));
    let host = pre_commit(&root.join("main"), &Policy::default());

    assert_eq!(ran, ["sandbox", "sandbox"]);
    assert_eq!(host, "repo");
}
