use super::*;
use crate::infra::fixture::{sh, temp_dir};

/// A thread without a repo works in $HOME, wherever codehead was opened.
#[test]
fn an_in_place_start_works_in_home() {
    let home = Path::new("/home/ada");

    let plan = plan(home, home, &Target::InPlace);

    assert_eq!(plan.dir, home);
    assert_eq!(plan.label, "ada");
    assert!(plan.worktree.is_none());
}

/// A repo on `main` with a branch `other` that changes `a`, and local changes: `a`, the new `n`.
fn changed_repo(tag: &str) -> PathBuf {
    let repo = temp_dir(&format!("start-switch-{tag}"));

    sh(
        &repo,
        "git init -q -b main && git config user.name t && git config user.email t@t \
         && echo 1 > a && git add a && git commit -qm 1 \
         && git switch -qc other && echo 2 > a && git commit -qam 2 && git switch -q main \
         && echo mine > a && echo new > n",
    );

    repo
}

/// The branch switch of a start on BRANCH in REPO.
fn switch_to(repo: &Path, branch: &str, stash: bool) -> Result<(), String> {
    let target = Target::Checkout {
        branch: branch.into(),
        switch: true,
        stash,
    };

    let start = Start {
        repo,
        target: &target,
        message: "task",
        agents: &[],
        flows: &[],
        title_set: false,
        access: &crate::domain::sandbox_access::Access::default(),
        device: None,
        space: None,
        outside: &[],
    };

    prepare_target(&start, &plan(repo, repo, &target))
}

fn changes(repo: &Path) -> (String, String) {
    (
        sh(repo, "git branch --show-current"),
        sh(repo, "git status --porcelain && cat a && cat n"),
    )
}

#[test]
fn a_refused_switch_leaves_the_checkout_as_it_was() {
    let repo = changed_repo("refused");
    let before = changes(&repo);

    let error = switch_to(&repo, "other", false).unwrap_err();

    assert!(error.contains("overwritten by checkout"), "{error}");
    assert_eq!(changes(&repo), before);
    assert_eq!(git_stash::stashes(&repo).unwrap(), []);
}

#[test]
fn a_stash_that_did_not_help_comes_back() {
    let repo = changed_repo("again");
    let before = changes(&repo);

    switch_to(&repo, "gone", true).unwrap_err();

    assert_eq!(changes(&repo), before);
    assert_eq!(git_stash::stashes(&repo).unwrap(), []);
}

#[test]
fn the_stash_of_a_switch_waits_on_the_branch_it_came_from() {
    let repo = changed_repo("waits");
    let before = changes(&repo);

    switch_to(&repo, "other", true).unwrap();

    assert_eq!(sh(&repo, "git status --porcelain && cat a"), "2\n");

    let (commit, name) = git_stash::stashes(&repo).unwrap().remove(0);

    assert!(name.contains(&stash_prefix("main")), "{name}");

    sh(&repo, "git switch -q main");
    git_stash::pop(&repo, &commit).unwrap();

    assert_eq!(changes(&repo), before);
}

/// 0 local change to stash: the form shows what git said about the switch.
#[test]
fn a_switch_that_fails_in_a_clean_checkout_keeps_its_own_error() {
    let repo = changed_repo("clean");

    sh(&repo, "git checkout -q a && rm n");

    let error = switch_to(&repo, "gone", true).unwrap_err();

    assert!(error.contains("gone"), "{error}");
}

/// A stash git refuses: the line says so, next to what git said about the switch.
#[test]
fn a_stash_that_fails_says_why() {
    let repo = changed_repo("locked");
    let before = changes(&repo);

    std::fs::write(repo.join(".git/index.lock"), "").unwrap();

    let error = switch_to(&repo, "other", true).unwrap_err();

    std::fs::remove_file(repo.join(".git/index.lock")).unwrap();

    let line = error.lines().find(|line| line.contains("git stash \"")).unwrap();

    assert!(line.contains("failed: "), "{error}");
    assert_eq!(changes(&repo), before);
}
