use super::*;
use crate::infra::fixture::sh;

/// `main` and `feat` change line 1 of `x`, on `feat`.
fn diverged(name: &str) -> PathBuf {
    let dir = crate::infra::fixture::temp_dir(name);

    sh(
        &dir,
        "git init -q -b main && git config user.email t@t && git config user.name t && git config commit.gpgsign false && \
         echo base > x && git add x && git commit -qm base && git switch -q -c feat && \
         echo feat > x && git commit -qam feat && git switch -q main && echo main > x && git commit -qam main && git switch -q feat",
    );
    dir
}

#[test]
fn a_stopped_merge_continues_as_a_merge() {
    let dir = diverged("merge-continue");

    sh(&dir, "git merge -q main > /dev/null 2>&1 || true");
    let changes = load(&dir).unwrap();

    assert_eq!(changes.stopped, Some(vec!["x".to_string()]));
    assert_eq!(changes.stopped_step(), "merge");

    sh(&dir, "echo both > x && git add x");
    run_op(&dir, &Op::Continue).unwrap();

    assert!(!stopped(&dir));
    assert_eq!(sh(&dir, "git rev-list --parents -n1 HEAD | wc -w").trim(), "3");

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_stopped_merge_aborts() {
    let dir = diverged("merge-abort");

    sh(&dir, "git merge -q main > /dev/null 2>&1 || true");
    run_op(&dir, &Op::Abort).unwrap();

    assert!(!stopped(&dir));
    assert_eq!(std::fs::read_to_string(dir.join("x")).unwrap(), "feat\n");

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_stopped_rebase_continues_as_a_rebase() {
    let dir = diverged("rebase-continue");

    assert!(run_op(&dir, &Op::Update("main".into())).is_err());
    assert_eq!(load(&dir).unwrap().stopped_step(), "rebase");

    sh(&dir, "echo both > x && git add x");
    run_op(&dir, &Op::Continue).unwrap();

    assert!(!stopped(&dir));
    assert_eq!(sh(&dir, "git log --format=%s").trim(), "feat\nmain\nbase");

    let _ = std::fs::remove_dir_all(dir);
}

/// An `exec` line in the todo is a program the agent chose: never run it outside the sandbox.
#[test]
fn a_rebase_with_commands_left_is_not_continued() {
    let dir = diverged("rebase-exec");

    sh(&dir, "git rebase -q --exec 'touch ran' main > /dev/null 2>&1 || true");
    sh(&dir, "echo both > x && git add x");

    let done = run_op(&dir, &Op::Continue);

    assert!(done.unwrap_err().contains("runs commands (exec)"));
    assert!(!dir.join("ran").exists());

    run_op(&dir, &Op::Abort).unwrap();

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_tag_with_the_branch_name_changes_nothing() {
    let dir = diverged("branch-tag");

    sh(&dir, "git tag feat main");

    assert_eq!(branch(&dir).as_deref(), Some("feat"));

    sh(&dir, "git switch -q --detach");

    assert_eq!(branch(&dir), None);

    let _ = std::fs::remove_dir_all(dir);
}

fn comment(at: u64) -> Comment {
    Comment {
        id: "c1".into(),
        path: "x".into(),
        line: 1,
        text: "why?".into(),
        at,
        ..Default::default()
    }
}

/// A comment on code that was committed before it: open until a later commit changes the file.
#[test]
fn a_comment_on_committed_code_waits_for_a_commit() {
    let dir = diverged("comment-committed");
    let now = crate::engine::now_ms();
    let later = comment(now + 60_000);
    let earlier = comment(now - 3_600_000);

    assert_eq!(committed(&[later], &dir), [] as [String; 0]);
    assert_eq!(committed(std::slice::from_ref(&earlier), &dir), ["c1"]);

    sh(&dir, "echo dirty > x");

    assert_eq!(committed(&[earlier], &dir), [] as [String; 0]);

    let _ = std::fs::remove_dir_all(dir);
}
