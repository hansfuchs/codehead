use super::*;

#[test]
fn naming_rules() {
    assert!(check_title("menu: live quick commands").is_ok());
    assert!(check_title("live quick commands").is_err(), "0 area");
    assert!(check_title("misc: improvements #8").is_err());
    assert!(check_title("ui: misc. improvements").is_err());
    assert!(check_title("ui: tweaks 2").is_err());
    assert!(check_title(&format!("ui: {}", "x".repeat(80))).is_err());
    assert!(check_branch("feat/menu-live-commands").is_ok());
    assert!(check_branch("task/menu-live").is_err());
    assert!(check_branch("feat/Menu_live").is_err());
    assert!(check_branch("feat/menu--live").is_err());
    assert_eq!(kind_of("fix/nav-crash"), Some("fix"));
    assert_eq!(kind_of("task/x"), None);
    assert_eq!(area_of("menu: live quick commands").as_deref(), Some("menu"));
    assert_eq!(area_of("fix the menu"), None);
    assert_eq!(area_of("a b: c"), None);
}

#[test]
fn rename_branch_moves_the_branch_and_its_upstream() {
    use std::process::{Command, Stdio};
    let base = std::env::temp_dir().join(format!("ch-rename-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);

    std::fs::create_dir_all(&base).unwrap();

    let sh = |script: &str| {
        assert!(
            Command::new("sh")
                .arg("-c")
                .arg(script)
                .current_dir(&base)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .unwrap()
                .success(),
            "{script}"
        );
    };

    sh(
        "git init -q --bare -b main remote.git && git clone -q remote.git r 2>/dev/null; cd r && git -c user.email=t@t -c user.name=t commit -q --allow-empty -m 1 && git push -q origin main && git worktree add -q -b task/x ../w && cd ../w && git push -q -u origin task/x",
    );
    let checkout = base.join("w");

    assert!(rename_branch(&checkout, "main", "feat/y").is_err(), "default branch");

    let out = rename_branch(&checkout, "task/x", "feat/menu-y").unwrap();

    assert!(out.contains("task/x → feat/menu-y"), "{out}");
    assert_eq!(crate::domain::threads::current_branch(&checkout), "feat/menu-y");

    // 0 GitHub: the new name pushed, its upstream set
    let up = crate::domain::threads::git(&checkout, &["rev-parse", "--abbrev-ref", "feat/menu-y@{upstream}"]).1;

    assert_eq!(up.trim(), "origin/feat/menu-y");
    assert!(
        rename_branch(&checkout, "feat/menu-y", "feat/menu-y")
            .unwrap()
            .contains("unchanged")
    );

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_title_branches_off_a_landed_branch_of_an_existing_checkout() {
    use std::process::{Command, Stdio};
    let base = std::env::temp_dir().join(format!("ch-landed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);

    std::fs::create_dir_all(&base).unwrap();

    let sh = |script: &str| {
        let ok = Command::new("sh")
            .arg("-c")
            .arg(script)
            .current_dir(&base)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success();

        assert!(ok, "{script}");
    };

    sh(
        "git init -q -b main r && cd r && git -c user.email=t@t -c user.name=t commit -q --allow-empty -m 1 && git switch -q -c feat/old && echo x > wip.txt",
    );
    let repo = base.join("r");

    let out = branch_off_landed(&repo, "feat/new");

    assert!(out.contains("feat/old is in main already → feat/new"), "{out}");
    assert_eq!(crate::domain::threads::current_branch(&repo), "feat/new");
    assert!(repo.join("wip.txt").is_file());

    sh("cd r && git -c user.email=t@t -c user.name=t commit -q --allow-empty -m 2");

    let out = branch_off_landed(&repo, "feat/other");

    assert!(out.starts_with("branch kept: feat/new"), "{out}");
    assert_eq!(crate::domain::threads::current_branch(&repo), "feat/new");

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn counted_names_1_thing_without_an_s() {
    assert_eq!(
        [0, 1, 2].map(|count| super::counted(count, "file")),
        ["0 files", "1 file", "2 files"]
    );
}

/// A branch that tracks a branch of another name (`git switch -c feat origin/main`) never renames that one.
#[test]
fn rename_branch_leaves_a_remote_branch_of_another_name() {
    let base = crate::infra::fixture::temp_dir("rename-upstream");

    crate::infra::fixture::sh(
        &base,
        "git init -q --bare -b main remote.git && git clone -q remote.git r 2>/dev/null; cd r && git checkout -q -B main && git commit -q --allow-empty -m 1 && git push -q origin main && git switch -q -c feat origin/main",
    );
    rename_branch(&base.join("r"), "feat", "feat/new").unwrap();

    let heads = crate::domain::threads::git(&base.join("remote.git"), &["branch", "--format=%(refname:short)"]).1;

    assert_eq!(heads.trim(), "main");
    assert_eq!(crate::domain::threads::current_branch(&base.join("r")), "feat/new");
}

/// A push that fails after the local rename: Ok with a note, so the record follows the branch.
#[test]
fn rename_branch_keeps_the_local_rename_when_the_push_fails() {
    let base = crate::infra::fixture::temp_dir("rename-offline");

    crate::infra::fixture::sh(
        &base,
        "git init -q --bare -b main remote.git && git clone -q remote.git r 2>/dev/null; cd r && git checkout -q -B main && git commit -q --allow-empty -m 1 && git push -q origin main && git switch -q -c feat && git push -q -u origin feat && mv ../remote.git ../gone.git",
    );

    let done = rename_branch(&base.join("r"), "feat", "feat/new");

    assert!(done.is_ok(), "{done:?}");
    assert_eq!(crate::domain::threads::current_branch(&base.join("r")), "feat/new");
}
