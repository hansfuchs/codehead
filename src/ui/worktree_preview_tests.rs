use super::*;
use crate::infra::fixture::{sh, temp_dir};
use std::path::PathBuf;

/// Repo `r` with a remote and worktree `w` on `feat`, and a saved thread on it.
fn thread_on_worktree(tag: &str) -> (PathBuf, store::Thread) {
    let base = temp_dir(tag);

    sh(
        &base,
        "git init -q --bare -b main o.git && git clone -q o.git r 2>/dev/null; cd r && git checkout -q -B main \
         && git commit -q --allow-empty -m 1 && git push -q origin main && git worktree add -q -b feat ../w",
    );

    let mut thread = store::Thread::new(tag, "task", &base.join("r"), vec!["ada".into()]);

    thread.worktree = Some(base.join("w").display().to_string());
    thread.branch = Some("feat".into());
    thread.save().unwrap();

    (base, thread)
}

fn delete(base: &Path, thread: &store::Thread) -> (String, Option<String>) {
    let row = crate::domain::threads::row_of(&thread.id).unwrap();
    let (lines, error) = remove(&base.join("r"), &[row], &base.join("logs"));
    let text: Vec<String> = lines.iter().map(ToString::to_string).collect();

    (text.join("\n"), error)
}

fn has_branch(base: &Path, branch: &str) -> bool {
    git(
        &base.join("r"),
        &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{branch}")],
    )
    .0
}

/// Uncommitted files go to a stash, the worktree, its thread and its branch go.
#[test]
fn a_delete_stashes_and_drops_the_worktree() {
    let (base, thread) = thread_on_worktree("delete-clean");

    sh(&base, "echo x > w/new.txt");

    let (text, error) = delete(&base, &thread);

    assert_eq!(error, None, "{text}");
    assert!(
        text.contains("1 uncommitted file stashed") && text.contains("branch deleted"),
        "{text}"
    );
    assert!(!base.join("w").exists() && !has_branch(&base, "feat") && store::load(&thread.id).is_none());
    assert!(
        git(&base.join("r"), &["stash", "list"])
            .1
            .contains("feat before worktree removal")
    );
}

/// The branch the worktree is on now decides: its commits keep it, and a branch of another name never goes.
#[test]
fn only_the_threads_own_merged_branch_goes() {
    let (base, thread) = thread_on_worktree("delete-branches");

    sh(&base.join("w"), "git switch -q -c other");

    let (text, error) = delete(&base, &thread);

    assert_eq!(error, None, "{text}");
    assert!(text.contains("branch other kept: not the thread's branch"), "{text}");
    assert!(has_branch(&base, "other") && has_branch(&base, "feat"));

    let (base, thread) = thread_on_worktree("delete-ahead");

    sh(&base.join("w"), "git commit -q --allow-empty -m work");

    let (text, _) = delete(&base, &thread);

    assert!(text.contains("branch kept: 1 unpushed commit"), "{text}");
    assert!(has_branch(&base, "feat") && !base.join("w").exists());
}

/// A detached HEAD with commits on 0 branch: a failure, and the thread stays with its worktree.
#[test]
fn a_detached_head_with_commits_stays() {
    let (base, thread) = thread_on_worktree("delete-detached");

    sh(
        &base.join("w"),
        "git switch -q --detach && git commit -q --allow-empty -m loose",
    );

    let (text, error) = delete(&base, &thread);

    assert!(error.is_some_and(|why| why.contains("1 unpushed commit")), "{text}");
    assert!(base.join("w").is_dir() && store::load(&thread.id).is_some());

    let _ = store::delete(&thread.id);
}

/// A stash that fails (files with conflicts) loses 0 files: worktree and thread stay.
#[test]
fn a_failed_stash_keeps_the_worktree() {
    let (base, thread) = thread_on_worktree("delete-conflict");

    sh(
        &base.join("w"),
        "echo a > f && git add f && git commit -q -m a && git switch -q -c side HEAD~1 && echo b > f && git add f \
         && git commit -q -m b && git switch -q feat; git merge -q side || true",
    );

    let (text, error) = delete(&base, &thread);

    assert!(error.is_some(), "{text}");
    assert!(base.join("w/f").is_file() && store::load(&thread.id).is_some());

    let _ = store::delete(&thread.id);
}

/// Another open thread works in the worktree: only the record goes.
#[test]
fn a_shared_worktree_stays() {
    let (base, thread) = thread_on_worktree("delete-shared");
    let mut other = store::Thread::new("other", "task", &base.join("w"), vec!["bob".into()]);

    other.worktree.clone_from(&thread.worktree);
    other.save().unwrap();

    let (text, error) = delete(&base, &thread);

    assert_eq!(error, None, "{text}");
    assert!(text.contains("another open thread works in it"), "{text}");
    assert!(base.join("w").is_dir() && has_branch(&base, "feat") && store::load(&thread.id).is_none());

    let _ = store::delete(&other.id);
}
