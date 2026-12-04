use super::*;

/// Repos `a` and `b` (1 commit each) under a new temp dir named after TEST.
fn two_repos(test: &str) -> (PathBuf, PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("ch-move-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);

    std::fs::create_dir_all(&base).unwrap();
    let base = PathBuf::from(real(&base.to_string_lossy()));

    for name in ["a", "b"] {
        let status = std::process::Command::new("sh")
            .arg("-c")
            .arg(format!(
                "git init -q -b main {name} && cd {name} && git -c user.email=t@t -c user.name=t commit -q --allow-empty -m 1"
            ))
            .current_dir(&base)
            .status()
            .unwrap();

        assert!(status.success());
    }

    (base.join("a"), base.join("b"), base)
}

fn pick(repo: Option<&Path>) -> Edit {
    Edit {
        title: "t".into(),
        repo: repo.map(|path| path.display().to_string()),
        agents: vec!["ada".into()],
        ..Edit::default()
    }
}

/// Auto, the work dir's repo, the repo the thread names already, a dir of 0 git: the label only.
/// Another repo: the move.
#[test]
fn only_another_git_repo_moves_the_thread() {
    let (repo_a, repo_b, base) = two_repos("target");
    let mut thread = store::Thread::new("t", "task", &repo_a, vec!["ada".into()]);

    assert_eq!(move_target(&thread, &pick(None)), None);
    assert_eq!(move_target(&thread, &pick(Some(Path::new("")))), None);
    assert_eq!(move_target(&thread, &pick(Some(&repo_a))), None);
    assert_eq!(move_target(&thread, &pick(Some(&base))), None);
    assert_eq!(move_target(&thread, &pick(Some(&repo_b))), Some(repo_b.clone()));

    // the label names B already (the form shows it): 0 move again
    thread.repo = Some(repo_b.display().to_string());

    assert_eq!(move_target(&thread, &pick(Some(&repo_b))), None);

    std::fs::remove_dir_all(&base).unwrap();
}

/// A save with auto or the work dir's repo: the edit as before, 0 move (0 host call).
#[test]
fn an_edit_without_another_repo_changes_the_label_only() {
    let (repo_a, _, base) = two_repos("label");
    let thread = store::Thread::new("t", "task", &repo_a, vec!["ada".into()]);

    thread.save().unwrap();

    for edit in [pick(None), pick(Some(&repo_a))] {
        let out = edit_thread(&thread.id, &edit);
        let stored = store::load(&thread.id).unwrap();

        assert_eq!(out, Ok("0 changes".to_string()));
        assert_eq!(
            (stored.dir, stored.repo, stored.worktree_pending),
            (repo_a.display().to_string(), None, None)
        );
    }

    let _ = store::delete(&thread.id);

    std::fs::remove_dir_all(&base).unwrap();
}

fn edit_thread(id: &str, edit: &Edit) -> Result<String, String> {
    super::super::edit(id, edit)
}

/// 0 move for an archived thread, a sub-thread, a thread with running sub-threads, a worktree in
/// the making.
#[test]
fn a_move_is_refused_where_the_checkout_is_not_the_threads_alone() {
    let thread = store::Thread::new("t", "task", Path::new("/repos/a"), vec!["ada".into()]);

    let refused = |change: fn(&mut store::Thread)| {
        let mut other = thread.clone();

        change(&mut other);
        move_refusal(&other)
    };

    assert_eq!(move_refusal(&thread), None);
    assert!(refused(|record| record.state = "archived".into()).is_some());
    assert!(refused(|record| record.of = Some("parent".into())).is_some());
    assert!(refused(|record| record.kids = vec!["kid".into()]).is_some());
    assert!(refused(|record| record.worktree_pending = Some("task/x".into())).is_some());
}

/// The branch: `<prefix>/<slug of the title>`, `-2` while the branch exists in the repo.
#[test]
fn the_new_branch_is_named_after_the_title_and_free() {
    let (_, repo_b, base) = two_repos("branch");
    let prefix = crate::infra::config::prefix();

    assert_eq!(
        move_branch(&repo_b, "Fix the Login!", "id1"),
        format!("{prefix}/fix-the-login")
    );

    let status = std::process::Command::new("git")
        .args(["branch", &format!("{prefix}/fix-the-login")])
        .current_dir(&repo_b)
        .status()
        .unwrap();

    assert!(status.success());
    assert_eq!(
        move_branch(&repo_b, "Fix the Login!", "id1"),
        format!("{prefix}/fix-the-login-2")
    );
    assert_eq!(move_branch(&repo_b, "!!!", "id1"), format!("{prefix}/id1"));

    std::fs::remove_dir_all(&base).unwrap();
}
