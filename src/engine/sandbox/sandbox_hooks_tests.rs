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

/// A hook that reads a file next to itself (husky) runs, also where an earlier version left a link.
#[test]
fn a_hook_finds_the_files_next_to_it() {
    let root = repo("hooks-husky");
    let hooks = root.join("main/.git/hooks");
    let own = root.join("main/.git/codehead-sandbox/hooks");
    let mut policy = Policy::default();

    sh(
        &hooks,
        "echo 'echo helper' > h && printf '#!/bin/sh\\n. \"$(dirname \"$0\")/h\"\\n' > pre-commit",
    );
    std::fs::create_dir_all(&own).expect("dir");
    std::os::unix::fs::symlink(hooks.join("pre-commit"), own.join("pre-commit")).expect("link");
    attach(&[root.join("main")], &mut policy);

    assert_eq!(pre_commit(&root.join("wt"), &policy), "helper");

    std::fs::remove_file(hooks.join("pre-commit")).expect("hook");

    assert_eq!(pre_commit(&root.join("wt"), &policy), "");
}

/// A setup's own hooks land in the sandbox's dir: the sandbox's git runs them, host-side git still runs the repo's.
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

/// The agent writes the shared git dir: a link it plants there never leads the host's write to a file of the owner.
#[test]
fn a_planted_link_is_not_written_through() {
    let root = repo("hooks-link");
    let common = root.join("main/.git");
    let repo_hooks = common.join("hooks");
    let victim = root.join("victim");

    std::fs::write(&victim, "mine").expect("victim");
    std::fs::create_dir_all(common.join(DIR)).expect("dir");
    std::os::unix::fs::symlink(&victim, common.join(DIR).join("config")).expect("link");

    assert!(seed(&common, &repo_hooks).is_some());
    assert_eq!(std::fs::read_to_string(&victim).expect("victim"), "mine");

    std::fs::remove_dir_all(common.join(DIR)).expect("dir");
    std::fs::create_dir(root.join("elsewhere")).expect("dir");
    std::os::unix::fs::symlink(root.join("elsewhere"), common.join(DIR)).expect("link");

    assert_eq!(seed(&common, &repo_hooks), None);
    assert_eq!(std::fs::read_dir(root.join("elsewhere")).expect("dir").count(), 0);
}
