use crate::infra::fixture::sh;

use super::{moved, own_branches, report, snapshot};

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

    let lines = report(&worktree, &before, &own);

    assert_eq!(own, ["refs/heads/feat"]);
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("refs/heads/main: `git update-ref refs/heads/main ")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("refs/replace/") && line.contains("update-ref -d")),
        "{lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.starts_with("refs/heads/feat")),
        "{lines:?}"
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
