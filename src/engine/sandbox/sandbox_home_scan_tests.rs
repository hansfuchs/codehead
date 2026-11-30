use super::*;

/// A linked worktree (`.git` file): its top 3 levels; a main checkout (`.git` dir): all levels.
#[test]
fn linked_worktrees_are_scanned_3_levels_deep() {
    let home = crate::infra::fixture::temp_dir("scan-depth");
    let linked = home.join("worktrees/task");
    let main = home.join("repo");

    for dir in [linked.join("a/b/c/d"), main.join(".git"), main.join("a/b/c/d")] {
        std::fs::create_dir_all(dir).unwrap();
    }

    std::fs::write(linked.join(".git"), "gitdir: /elsewhere").unwrap();

    for file in [
        linked.join(".env"),
        linked.join("a/b/c/deep.pem"),
        linked.join("a/b/c/d/deeper.pem"),
        main.join("a/b/c/d/deeper.pem"),
    ] {
        std::fs::write(file, "").unwrap();
    }

    let mut found = Vec::new();

    scan(&home, usize::MAX, &[], &mut found);
    found.sort();

    assert_eq!(
        found,
        [
            main.join("a/b/c/d/deeper.pem"),
            linked.join(".env"),
            linked.join("a/b/c/deep.pem")
        ]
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
