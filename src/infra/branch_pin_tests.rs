use super::*;
use std::process::{Command, Stdio};

#[test]
fn a_pinned_worktree_switches_back_detached_and_rebase_pass_repo_hooks_run() {
    let base = std::env::temp_dir().join(format!("ch-branchpin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);

    std::fs::create_dir_all(&base).unwrap();

    // macOS: the temp dir is a link (/var → /private/var), git names the real path
    let base = base.canonicalize().unwrap();

    let run = |script: &str| {
        Command::new("sh")
            .arg("-c")
            .arg(script)
            .current_dir(&base)
            .env_remove("CODEHEAD_ALLOW_SWITCH")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success()
    };

    let sh = |script: &str| assert!(run(script), "{script}");
    let cfg = "git config user.email t@t && git config user.name t";

    sh(&format!(
        "git init -q -b main r && cd r && {cfg} && mkdir .hooks && printf '#!/bin/sh\\ntouch \"$(git rev-parse --git-dir)/pre-commit-ran\"\\n' > .hooks/pre-commit && chmod +x .hooks/pre-commit && git add .hooks && git commit -qm a && git config core.hooksPath .hooks && git branch feat && git commit -q --allow-empty -m b && git switch -q -c other"
    ));
    sh("cd r && git worktree add -q ../w feat");
    let work_tree = base.join("w");

    pin(&work_tree, "feat").unwrap_or_else(|error| panic!("{error}"));
    let branch = || crate::domain::threads::current_branch(&work_tree);

    // a switch: back on feat, exit 1 (the `&&` chain stops), untracked files stay
    sh("cd w && echo u > u");

    assert!(!run("cd w && git checkout -q main && touch pulled"));
    assert_eq!(branch(), "feat");
    assert!(work_tree.join("u").exists() && !work_tree.join("pulled").exists());
    assert!(!run("cd w && git switch -q -c side"));
    assert_eq!(branch(), "feat");

    // override, detached HEAD, rebase: pass
    sh("cd w && CODEHEAD_ALLOW_SWITCH=1 git switch -q main && CODEHEAD_ALLOW_SWITCH=1 git switch -q feat");
    sh("cd w && git switch -q --detach && git switch -q feat");
    sh(&format!(
        "cd w && {cfg} && rm u && git commit -q --allow-empty -m c && git rebase -q main"
    ));

    assert_eq!(branch(), "feat");

    // the repo's own hooks still run; the main checkout: 0 pin
    let gitdir = PathBuf::from(git(&work_tree, &["rev-parse", "--absolute-git-dir"]).1.trim());

    assert!(gitdir.join("pre-commit-ran").exists());

    // a relative `core.hooksPath`: the main checkout's hook, never the agent's copy in the worktree
    assert_eq!(
        std::fs::read_link(gitdir.join("codehead-hooks/pre-commit")).unwrap(),
        base.join("r/.hooks/pre-commit")
    );

    pin(&base.join("r"), "other").unwrap();
    sh("cd r && git switch -q main");
    let _ = std::fs::remove_dir_all(base);
}

/// The shim's check in the sandbox (0 hook of the worktree runs there): a switch off the
/// pinned branch goes back with exit 1, a detached HEAD and the way back pass.
#[test]
fn held_switches_a_sandboxed_worktree_back() {
    let base = crate::infra::fixture::temp_dir("branchpin-held")
        .canonicalize()
        .unwrap();

    crate::infra::fixture::sh(
        &base,
        "git init -q -b main r && cd r && git commit -q --allow-empty -m a && git branch feat && git branch other \
         && git worktree add -q ../w feat && echo feat > .git/worktrees/w/codehead-branch",
    );

    let work_tree = base.join("w");
    let globals: Vec<std::ffi::OsString> = vec!["-C".into(), work_tree.clone().into()];

    let held_with = |words: &[&str]| {
        let args: Vec<std::ffi::OsString> = globals.iter().cloned().chain(words.iter().map(Into::into)).collect();

        held(Path::new("git"), &args, &globals)
    };

    let branch = || crate::domain::threads::current_branch(&work_tree);

    let off = held_with(&["switch", "-q", "other"]);

    assert_eq!((off, branch()), (1, "feat".to_string()));

    let detached = held_with(&["switch", "-q", "--detach"]);
    let back = held_with(&["switch", "-q", "feat"]);

    assert_eq!((detached, back, branch()), (0, 0, "feat".to_string()));
}
