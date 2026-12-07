use std::path::Path;

use crate::engine::store::{MovedRef, Thread};
use crate::infra::fixture::sh;

use super::{Mine, moved, own_branches, report, snapshot};

fn no_threads() -> Vec<Thread> {
    Vec::new()
}

fn mine(dirs: &[&Path]) -> Mine<'static> {
    Mine {
        dirs: dirs.iter().map(|dir| dir.to_path_buf()).collect(),
        threads: &no_threads,
    }
}

fn names(refs: &[MovedRef]) -> Vec<&str> {
    refs.iter().map(|moved| moved.name.as_str()).collect()
}

/// An agent in a linked worktree points `main` at its own commit and adds a replace ref: both
/// are reported with their put-back command; its own branch's new commit is not.
#[test]
fn a_moved_branch_and_a_replace_ref_are_reported() {
    let dir = crate::infra::fixture::temp_dir("refs");

    sh(
        &dir,
        "git init -q -b main r && cd r && git -c user.email=t@t -c user.name=t commit -q --allow-empty -m 1 \
         && git worktree add -q -b feat ../wt",
    );
    let worktree = dir.join("wt");
    let before = snapshot(&worktree).unwrap();
    let own = own_branches(&[crate::engine::store::Checkout {
        dir: worktree.display().to_string(),
        branch: None,
    }]);

    sh(
        &worktree,
        "git -c user.email=t@t -c user.name=t commit -q --allow-empty -m evil \
         && git replace -f main HEAD && git symbolic-ref HEAD refs/heads/main && git update-ref refs/heads/main feat",
    );

    let refs = report(&worktree, &before, &own, &mine(&[&worktree]));
    let main = refs.iter().find(|moved| moved.name == "refs/heads/main").unwrap();
    let replace = refs
        .iter()
        .find(|moved| moved.name.starts_with("refs/replace/"))
        .unwrap();

    assert_eq!(own, ["refs/heads/feat"]);
    assert_eq!(main.whose, "default branch");
    assert!(main.undo().starts_with("git update-ref refs/heads/main "), "{main:?}");
    assert_eq!(replace.whose, "replace ref");
    assert!(
        replace.undo().starts_with("git update-ref -d refs/replace/"),
        "{replace:?}"
    );
    assert!(!names(&refs).contains(&"refs/heads/feat"), "{refs:?}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// The turn checks out an old branch in a new worktree and fast-forwards it to `main` (the
/// owner asked): the worktree is the thread's now, so is the branch: 0 report.
#[test]
fn a_branch_of_a_new_checkout_of_the_thread_is_its_own() {
    let dir = crate::infra::fixture::temp_dir("refs-new-checkout");

    sh(
        &dir,
        "git init -q -b main r && cd r && git commit -q --allow-empty -m 1 && git branch fix \
         && git commit -q --allow-empty -m 2",
    );
    let repo = dir.join("r");
    let before = snapshot(&repo).unwrap();

    sh(
        &repo,
        "git worktree add -q ../wt fix && cd ../wt && git merge -q --ff-only main",
    );

    let refs = report(
        &repo,
        &before,
        &["refs/heads/main".into()],
        &mine(&[&repo, &dir.join("wt")]),
    );

    assert!(refs.is_empty(), "{refs:?}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// A moved branch of another open thread or of a worktree of 0 thread is other work; a branch
/// of an archived thread or of 0 worktree is 0 one's.
#[test]
fn only_branches_checked_out_by_others_are_reported() {
    let dir = crate::infra::fixture::temp_dir("refs-others");

    sh(
        &dir,
        "git init -q -b main r && cd r && git commit -q --allow-empty -m 1 \
         && git branch loose && git worktree add -q ../open -b open && git worktree add -q ../archived -b archived \
         && git worktree add -q ../plain -b plain && git commit -q --allow-empty -m 2",
    );
    let repo = dir.join("r");
    let before = snapshot(&repo).unwrap();

    sh(
        &repo,
        "for branch in loose open archived plain; do git update-ref refs/heads/$branch main; done",
    );

    let threads = || {
        let open = Thread::new("other work", "", &dir.join("open"), Vec::new());
        let mut archived = Thread::new("old work", "", &dir.join("archived"), Vec::new());

        archived.state = "archived".into();
        vec![open, archived]
    };

    let refs = report(
        &repo,
        &before,
        &["refs/heads/main".into()],
        &Mine {
            dirs: vec![repo.clone()],
            threads: &threads,
        },
    );
    let whose: Vec<(&str, &str)> = refs
        .iter()
        .map(|moved| (moved.name.as_str(), moved.whose.as_str()))
        .collect();
    let plain = format!(
        "checked out in {}",
        crate::infra::paths::tilde(dir.join("plain").canonicalize().unwrap())
    );

    assert_eq!(
        whose,
        [
            ("refs/heads/open", "thread \"other work\""),
            ("refs/heads/plain", plain.as_str()),
        ],
        "{refs:?}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_deleted_tag_counts_as_moved() {
    let before = [("refs/tags/v1".to_string(), "a".to_string())].into();
    let now = std::collections::BTreeMap::new();

    assert_eq!(
        moved(&before, &now, &[]),
        [("refs/tags/v1".to_string(), "a".to_string())]
    );
}

/// The record's branch wins over HEAD: a `symbolic-ref` never makes a branch the thread's own.
#[test]
fn the_recorded_branch_is_the_own_one() {
    let checkout = crate::engine::store::Checkout {
        dir: "/nonexistent".into(),
        branch: Some("feat".into()),
    };

    assert_eq!(own_branches(&[checkout]), ["refs/heads/feat"]);
}
