use super::*;

fn repo(name: &str) -> std::path::PathBuf {
    let dir = crate::infra::fixture::temp_dir(name);

    crate::infra::fixture::sh(
        &dir,
        "git init -q && git config user.email t@t && git config user.name t && echo a > a && git add a",
    );
    dir
}

/// Each hook runs through the wrapper, commit-msg may edit the message, the commit itself runs 0 hook.
#[test]
fn hooks_run_through_the_wrapper_and_the_commit_runs_none() {
    let dir = repo("commit-hooks");
    let hooks = dir.join(".git/hooks");

    crate::infra::fixture::sh(
        &dir,
        "printf '#!/bin/sh\\necho pre >> ran\\n' > .git/hooks/pre-commit && \
         printf '#!/bin/sh\\necho \"$(cat \"$1\") [checked]\" > \"$1\"\\n' > .git/hooks/commit-msg && \
         chmod +x .git/hooks/*",
    );
    let wrapped = std::cell::Cell::new(0);

    let done = commit_with(&dir, "feat: a", |program| {
        wrapped.set(wrapped.get() + 1);
        Command::new(program)
    });

    let subject = crate::infra::git::line(&dir, &["log", "-1", "--format=%s"]);

    assert_eq!(done, Ok(String::new()));
    assert_eq!(subject.as_deref(), Some("feat: a [checked]"));
    assert_eq!(
        std::fs::read_to_string(dir.join("ran")).unwrap(),
        "pre\n",
        "pre-commit ran once"
    );
    assert_eq!(
        wrapped.get(),
        4,
        "pre-commit, prepare-commit-msg, commit-msg, post-commit"
    );
    assert!(hooks.is_dir());

    let _ = std::fs::remove_dir_all(&dir);
}

/// A failed pre-commit hook: 0 commit, its output in the error.
#[test]
fn a_failed_hook_stops_the_commit() {
    let dir = repo("commit-hooks-fail");

    crate::infra::fixture::sh(
        &dir,
        "printf '#!/bin/sh\\necho lint failed\\nexit 1\\n' > .git/hooks/pre-commit && chmod +x .git/hooks/pre-commit",
    );

    let done = commit_with(&dir, "feat: a", |program| Command::new(program));

    let head = crate::infra::git::line(&dir, &["rev-parse", "--verify", "-q", "HEAD"]);

    assert!(done.unwrap_err().contains("lint failed"));
    assert_eq!(head, None);

    let _ = std::fs::remove_dir_all(&dir);
}

/// A hook that stages a file: the commit says so.
#[test]
fn a_hook_that_changes_the_index_is_named() {
    let dir = repo("commit-hooks-index");

    crate::infra::fixture::sh(
        &dir,
        "printf '#!/bin/sh\\necho b > b && git add b\\n' > .git/hooks/pre-commit && chmod +x .git/hooks/pre-commit",
    );

    let done = commit_with(&dir, "feat: a", |program| Command::new(program));

    assert_eq!(
        done.as_deref(),
        Ok("committed · the hooks changed the staged files: read the commit")
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// A commit-msg hook that swaps the message for a link to a key: 0 commit, 0 key in a message.
#[test]
fn a_message_swapped_for_a_link_is_never_committed() {
    let dir = repo("commit-hooks-link");
    let secret = crate::infra::fixture::temp_dir("commit-hooks-secret").join("key");

    std::fs::write(&secret, "SECRET").unwrap();
    crate::infra::fixture::sh(
        &dir,
        &format!(
            "printf '#!/bin/sh\\nrm -f \"$1\" && ln -s {} \"$1\"\\n' > .git/hooks/commit-msg && chmod +x .git/hooks/commit-msg",
            secret.display()
        ),
    );

    let done = commit_with(&dir, "feat: a", |program| Command::new(program));

    let head = crate::infra::git::line(&dir, &["rev-parse", "--verify", "-q", "HEAD"]);

    assert!(done.unwrap_err().contains("no regular file"));
    assert_eq!(head, None);

    let _ = std::fs::remove_dir_all(&dir);
}

/// A file `git apply -3` left with markers, then staged: the commit names it.
#[test]
fn a_staged_conflict_marker_stops_the_commit() {
    let dir = repo("commit-markers");

    crate::infra::fixture::sh(
        &dir,
        "git commit -qm init && printf 'a\\n<<<<<<< ours\\nb\\n=======\\nc\\n>>>>>>> theirs\\n' > a && echo d > d && git add a d",
    );

    let refused = conflict_markers(&dir);

    assert_eq!(
        refused,
        Err("staged conflict markers in: a. Resolve them, or set conflict-marker-size in .gitattributes".into())
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// A staged change with 0 markers (a trailing space too) passes.
#[test]
fn a_clean_staged_change_passes_the_marker_check() {
    let dir = repo("commit-markers-clean");

    crate::infra::fixture::sh(&dir, "git commit -qm init && echo 'b ' >> a && git add a");

    let passed = conflict_markers(&dir);

    assert_eq!(passed, Ok(()));

    let _ = std::fs::remove_dir_all(&dir);
}

/// The pre-push hook gets git's arguments and stdin; one that fails: git never runs.
#[test]
fn a_push_hook_reads_the_refs_and_can_refuse() {
    let dir = repo("push-hook");

    crate::infra::fixture::sh(
        &dir,
        "git commit -qm init && git branch -M feat && git remote add origin ../nowhere.git && \
         printf '#!/bin/sh\\necho \"$1 $2\" > args\\ncat > input\\nexit 1\\n' > .git/hooks/pre-push && chmod +x .git/hooks/pre-push",
    );
    let head = crate::infra::git::line(&dir, &["rev-parse", "HEAD"]).unwrap();

    let hook = pre_push(&dir, "origin", "feat", "HEAD");
    let done = step_with(&dir, Some(&hook), &["branch", "after"], |program| Command::new(program));

    let zeros = "0".repeat(head.len());

    assert!(done.unwrap_err().contains("pre-push hook failed"));
    assert_eq!(
        crate::infra::git::line(&dir, &["rev-parse", "-q", "--verify", "after"]),
        None
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("args")).unwrap(),
        "origin ../nowhere.git\n"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("input")).unwrap(),
        format!("refs/heads/feat {head} refs/heads/feat {zeros}\n")
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// git itself runs 0 hook of the repo: outside the sandbox it is a program of the agent.
#[test]
fn the_step_after_the_hook_runs_none() {
    let dir = repo("step-hooks");

    crate::infra::fixture::sh(
        &dir,
        "git commit -qm init && printf '#!/bin/sh\\ntouch ran\\n' > .git/hooks/post-checkout && chmod +x .git/hooks/post-checkout",
    );

    step_with(&dir, None, &["switch", "-q", "-c", "other"], |program| {
        Command::new(program)
    })
    .unwrap();

    assert!(!dir.join("ran").exists());

    let _ = std::fs::remove_dir_all(&dir);
}
