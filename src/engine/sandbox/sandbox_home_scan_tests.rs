use super::*;

/// A git repo, linked (`.git` file) or main (`.git` dir): its top 3 levels. A worktree inside a
/// repo (`.claude/worktrees/agent`): the outer repo's levels, 0 new 3.
#[test]
fn git_repos_are_scanned_3_levels_deep() {
    let home = crate::infra::fixture::temp_dir("scan-depth");
    let linked = home.join(".work/task");
    let main = home.join(".work/repo");
    let nested = main.join(".claude/worktrees/agent");

    for dir in [
        linked.join("a/b/c/d"),
        main.join(".git"),
        main.join("a/b/c/d"),
        nested.join("a"),
    ] {
        std::fs::create_dir_all(dir).unwrap();
    }

    std::fs::write(linked.join(".git"), "gitdir: /elsewhere").unwrap();
    std::fs::write(nested.join(".git"), "gitdir: /elsewhere").unwrap();

    for file in [
        linked.join(".env"),
        linked.join("a/b/c/deep.pem"),
        linked.join("a/b/c/d/deeper.pem"),
        main.join(".env"),
        main.join("a/b/c/d/deeper.pem"),
        nested.join(".env"),
        nested.join("a/.env"),
    ] {
        std::fs::write(file, "").unwrap();
    }

    let mut found = Vec::new();

    scan(&home, usize::MAX, false, &[], &mut found);
    found.sort();

    assert_eq!(
        found,
        [
            nested.join(".env"),
            main.join(".env"),
            linked.join(".env"),
            linked.join("a/b/c/deep.pem")
        ]
    );

    let _ = std::fs::remove_dir_all(&home);
}

/// A hidden dir of $HOME: all levels; a visible one: 3 levels (Spotlight finds the rest); build
/// output: 0.
#[test]
fn hidden_dirs_whole_visible_dirs_top_levels() {
    let home = crate::infra::fixture::temp_dir("scan-top");

    for dir in ["visible/a/b/c/d", ".tool/a/b/c/d", ".tool/dist"] {
        std::fs::create_dir_all(home.join(dir)).unwrap();
    }

    for file in [
        "visible/a/b/c/top.pem",
        "visible/a/b/c/d/deep.pem",
        ".tool/a/b/c/d/deep.pem",
        ".tool/dist/out.pem",
    ] {
        std::fs::write(home.join(file), "").unwrap();
    }

    let mut found = Vec::new();

    walk_home(&home, &[], &mut found);
    found.sort();

    assert_eq!(
        found,
        [home.join(".tool/a/b/c/d/deep.pem"), home.join("visible/a/b/c/top.pem")]
    );

    let _ = std::fs::remove_dir_all(&home);
}

/// 0 scan in memory, 1 on disk: used at once (a spawn waits 0), a new scan in the background.
#[test]
fn a_stored_scan_is_used_without_waiting() {
    let home = crate::infra::fixture::temp_dir("scan-stored");
    let stored = home.join("stored.pem");

    store(&home, std::slice::from_ref(&stored));

    let found = found_in(&home);

    assert_eq!(found, [stored]);

    let _ = std::fs::remove_dir_all(&home);
}

/// 0 scan anywhere: 1 scan now.
#[test]
fn the_first_scan_runs_at_once() {
    let home = crate::infra::fixture::temp_dir("scan-first");

    std::fs::write(home.join("key.pem"), "").unwrap();

    let found = found_in(&home);

    assert_eq!(found, [home.join("key.pem")]);

    let _ = std::fs::remove_dir_all(&home);
}

/// `scanned`: false before the 1st scan of a $HOME (the host logs `scanning…`), true after.
#[test]
fn scanned_after_scan_now() {
    let home = crate::infra::fixture::temp_dir("scan-now");

    assert!(!scanned(&home));

    scan_now(&home);

    assert!(scanned(&home));

    let _ = std::fs::remove_dir_all(&home);
}
