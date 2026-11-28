use crate::infra::fixture::sh;
use std::process::Command;

use super::last_turn;
use crate::engine::edits;

/// An agent's turn edits a file and adds 1: `> undo` puts both back (0 other file rewritten) and
/// keeps the turn in a ref; a later edit by the owner blocks a 2nd undo of the same turn.
#[test]
fn undo_puts_the_files_back_and_keeps_the_turn() {
    let id = format!("undo-{}", std::process::id());
    let dir = std::env::temp_dir().join(format!("codehead-{id}"));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(crate::engine::store::thread_dir(&id)).unwrap();
    sh(
        &dir,
        "git init -q && echo one > a.txt && echo same > b.txt && git add -A && git -c user.email=t@t -c user.name=t commit -qm init",
    );

    let untouched = || std::fs::metadata(dir.join("b.txt")).unwrap().modified().unwrap();
    let mtime = untouched();

    edits::turn_start(&id, &dir, "ada", false);
    std::fs::write(dir.join("a.txt"), "two\n").unwrap();
    std::fs::write(dir.join("new.txt"), "added\n").unwrap();
    edits::turn_end(&id, &dir, "ada", true);

    let done = last_turn(&id, &dir);
    let kept = Command::new("git")
        .args(["rev-parse", "--verify", "-q", &format!("refs/codehead/undo/{id}")])
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(done.is_ok(), "{done:?}");
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "one\n");
    assert!(!dir.join("new.txt").exists());
    assert_eq!(untouched(), mtime, "a file the turn left alone is not rewritten");
    assert!(kept.status.success(), "the turn's state stays in a ref");

    std::fs::write(dir.join("a.txt"), "owner\n").unwrap();

    assert!(last_turn(&id, &dir).unwrap_err().contains("changed since"));

    let _ = std::fs::remove_dir_all(&dir);
}

/// A thread in a subdir of its repo: git names paths from the repo's top, the undo too.
#[test]
fn undo_works_from_a_subdir_of_the_repo() {
    let id = format!("undo-sub-{}", std::process::id());
    let repo = crate::infra::fixture::temp_dir(&id);
    let dir = repo.join("sub");

    std::fs::create_dir_all(crate::engine::store::thread_dir(&id)).unwrap();
    sh(
        &repo,
        "git init -q && mkdir sub && echo one > sub/a.txt && git add -A && git commit -qm init",
    );

    edits::turn_start(&id, &dir, "ada", false);
    std::fs::write(dir.join("a.txt"), "two\n").unwrap();
    std::fs::write(dir.join("new.txt"), "added\n").unwrap();
    edits::turn_end(&id, &dir, "ada", true);

    let done = last_turn(&id, &dir);

    assert!(done.is_ok(), "{done:?}");
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "one\n");
    assert!(!dir.join("new.txt").exists());

    let _ = std::fs::remove_dir_all(&repo);
}
