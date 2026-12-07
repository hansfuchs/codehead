use super::super::{NotArchived, archive};
use super::*;

use crate::infra::fixture::{sh, temp_dir};

/// Repo `r` (main: `.gitignore` of `.env*`, a `.env`), its worktree `w` on branch `feat`, the
/// `.env` copied in (the worktree setup's copy). A thread on `w`, saved.
fn thread_on_worktree(tag: &str) -> (PathBuf, store::Thread) {
    let base = temp_dir(tag);

    sh(
        &base,
        "git init -q -b main r && cd r && printf '.env*\\n' > .gitignore && echo A > .env && git add .gitignore && git commit -q -m 1 && git worktree add -q -b feat ../w && cp .env ../w/.env",
    );

    let mut thread = store::Thread::new(tag, "task", &base.join("r"), vec!["ada".into()]);

    thread.worktree = Some(base.join("w").display().to_string());
    thread.branch = Some("feat".into());
    thread.save().unwrap();

    (base, thread)
}

/// Commits not merged: the archive asks first (0 change), the yes archives, the branch goes.
#[test]
fn unmerged_commits_hold_the_archive() {
    let (base, thread) = thread_on_worktree("risk-unmerged");

    sh(
        &base.join("w"),
        "echo y > f.txt && git add f.txt && git commit -q -m work",
    );

    let held = archive(&thread.id, false);

    let Err(NotArchived::Held(lines)) = held else {
        panic!("held: {held:?}");
    };

    assert!(lines.iter().any(|line| line.starts_with("branch feat: ")), "{lines:?}");
    assert!(base.join("w").is_dir());
    assert_eq!(store::load(&thread.id).unwrap().state, thread.state);

    let out = archive(&thread.id, true).unwrap();

    assert!(
        out.contains("confirmed: branch feat") && out.contains("worktree removed"),
        "{out}"
    );
    assert!(!base.join("w").exists());
    assert!(
        !git(
            &base.join("r"),
            &["rev-parse", "--verify", "--quiet", "refs/heads/feat"]
        )
        .0
    );

    let _ = store::delete(&thread.id);
}

/// A submodule's commits on 0 remote and its uncommitted files: 0 stash keeps them.
#[test]
fn submodule_work_holds_the_archive() {
    let (base, thread) = thread_on_worktree("risk-submodule");

    sh(
        &base,
        "git init -q -b main sub && cd sub && git commit -q --allow-empty -m 1 && cd ../w && git -c protocol.file.allow=always submodule add -q ../sub s && git commit -q -m s && cd s && git commit -q --allow-empty -m local && echo x > new.txt",
    );

    let lines = of(&thread).unwrap();

    assert!(
        lines.contains(&"submodule s: 1 uncommitted files · 1 commits on 0 remote".to_string()),
        "{lines:?}"
    );

    let _ = store::delete(&thread.id);
}

/// A nested repo's commits, an ignored file the agent wrote: risks. The setup's `.env` copy
/// (the same as the main checkout's): 0 risk.
#[test]
fn nested_repo_and_ignored_files_hold_the_archive() {
    let (base, thread) = thread_on_worktree("risk-nested");

    sh(
        &base.join("w"),
        "git init -q -b main n && cd n && git commit -q --allow-empty -m 1 && echo B > ../.env.local",
    );

    let lines = of(&thread).unwrap();

    assert_eq!(
        lines,
        vec![
            "nested repo n: 1 commits on 0 remote".to_string(),
            "1 ignored files: .env.local".to_string()
        ]
    );

    let _ = store::delete(&thread.id);
}

/// A worktree inside the thread's worktree: out first (git forgets it), its branch goes.
#[test]
fn nested_worktree_goes_before_its_outer() {
    let (base, thread) = thread_on_worktree("risk-inner");

    sh(&base.join("r"), "git worktree add -q -b inner ../w/inner");

    let out = archive(&thread.id, false).unwrap();

    assert!(out.contains("worktree inner removed · branch inner deleted"), "{out}");
    assert!(!git(&base.join("r"), &["worktree", "list"]).1.contains("/w/inner"));
    assert!(
        !git(
            &base.join("r"),
            &["rev-parse", "--verify", "--quiet", "refs/heads/inner"]
        )
        .0
    );

    let _ = store::delete(&thread.id);
}

/// A worktree inside the thread's worktree that another open thread works in: 0 archive.
#[test]
fn nested_worktree_of_another_thread_refuses_the_archive() {
    let (base, thread) = thread_on_worktree("risk-shared");

    sh(&base.join("r"), "git worktree add -q -b inner ../w/inner");

    let other = store::Thread::new("inner", "task", &base.join("w/inner"), vec!["ada".into()]);

    other.save().unwrap();

    let out = archive(&thread.id, true);

    assert_eq!(
        out,
        Err(NotArchived::Failed("inner: another open thread works in it".into()))
    );
    assert!(base.join("w/inner").is_dir());

    let _ = store::delete(&thread.id);
    let _ = store::delete(&other.id);
}
