use super::*;

/// A thread without a repo works in $HOME, wherever codehead was opened.
#[test]
fn an_in_place_start_works_in_home() {
    let home = Path::new("/home/ada");

    let plan = plan(home, home, &Target::InPlace);

    assert_eq!(plan.dir, home);
    assert_eq!(plan.label, "ada");
    assert!(plan.worktree.is_none());
}

fn switch_with_stash(repo: &Path, branch: &str) -> Result<(), String> {
    let target = Target::Checkout {
        branch: branch.into(),
        switch: true,
        stash: true,
    };
    let access = crate::domain::sandbox_access::Access::default();
    let start = Start {
        repo,
        target: &target,
        message: "",
        agents: &[],
        sequences: &[],
        title_set: false,
        access: &access,
        device: None,
        space: None,
    };

    prepare_target(&start, &plan(repo, repo, &target))
}

#[test]
fn only_changes_that_block_the_switch_are_stashed() {
    use crate::infra::fixture::{sh, temp_dir};
    let repo = temp_dir("start-stash");

    sh(
        &repo,
        "git init -q -b main && git config user.email t@t && git config user.name t && echo a > f && git add f && git commit -qm i \
         && git switch -qc other && echo b > f && git commit -qam o && git switch -q main && echo mine > f",
    );

    // the branch is gone: 0 stash, the edit stays
    let error = switch_with_stash(&repo, "nope").unwrap_err();

    assert!(error.contains("nope"), "{error}");
    assert_eq!(std::fs::read_to_string(repo.join("f")).unwrap(), "mine\n");

    // the edit blocks the switch: stashed
    assert_eq!(switch_with_stash(&repo, "other"), Ok(()));
    assert_eq!(std::fs::read_to_string(repo.join("f")).unwrap(), "b\n");
}
