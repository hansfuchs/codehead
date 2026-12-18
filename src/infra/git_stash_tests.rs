use std::path::PathBuf;

use super::*;
use crate::infra::fixture::sh;

/// A repo with `kept.txt` committed, changed, and `new.txt` untracked.
fn changed_repo(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ch-stash-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    sh(
        &dir,
        "git init -q -b main && echo 1 > kept.txt && git add . && git commit -q -m 1 && echo 2 > kept.txt && echo new > new.txt",
    );

    dir
}

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap_or_default()
}

#[test]
fn a_changed_and_an_untracked_file_go_out_and_come_back() {
    let dir = changed_repo("back");
    let commit = push(&dir, "codehead: test").unwrap().unwrap();

    // a newer stash: the numbers move, the commit stays
    sh(&dir, "echo 3 > other.txt && git stash push -q -u -m 'codehead: test'");

    assert_eq!(
        (read(&dir, "kept.txt").trim(), dir.join("new.txt").exists()),
        ("1", false)
    );

    let mut files = pop(&dir, &commit).unwrap();

    files.sort();

    assert_eq!(files, ["kept.txt", "new.txt"]);
    assert_eq!(
        (read(&dir, "kept.txt").trim(), read(&dir, "new.txt").trim()),
        ("2", "new")
    );
    assert_eq!(stashes(&dir).unwrap().len(), 1, "only its own stash is dropped");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_conflict_keeps_the_stash_and_leaves_the_checkout_as_it_was() {
    let dir = changed_repo("conflict");
    let commit = push(&dir, "codehead: test").unwrap().unwrap();

    sh(&dir, "echo other > kept.txt && git commit -q -am 2");

    let error = pop(&dir, &commit).unwrap_err();

    assert!(error.contains("conflict in") && error.contains("kept.txt"), "{error}");
    assert_eq!(
        (read(&dir, "kept.txt").trim(), dir.join("new.txt").exists()),
        ("other", false)
    );
    assert_eq!(stashes(&dir).unwrap().len(), 1);

    // local changes: 0 apply over them
    sh(&dir, "echo mine > kept.txt");

    assert!(pop(&dir, &commit).unwrap_err().contains("local changes"));
    assert_eq!(read(&dir, "kept.txt").trim(), "mine");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_stash_that_is_gone_says_so() {
    let dir = changed_repo("gone");

    push(&dir, "codehead: test").unwrap();

    assert!(
        pop(&dir, "0123456789012345678901234567890123456789")
            .unwrap_err()
            .contains("gone")
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// The owner's untracked file has the name of a stashed one, and git status does not list it.
#[test]
fn an_untracked_file_of_the_owner_survives_a_stash_that_does_not_fit() {
    let dir = changed_repo("untracked");

    sh(&dir, "echo new > zz.txt");

    let commit = push(&dir, "codehead: test").unwrap().unwrap();

    sh(
        &dir,
        "git config status.showUntrackedFiles no && echo owner > new.txt && mkdir own && echo owner > own/file",
    );

    let error = pop(&dir, &commit).unwrap_err();

    assert!(error.contains("new.txt"), "{error}");
    assert_eq!(
        ["new.txt", "own/file", "kept.txt", "zz.txt"].map(|file| read(&dir, file)),
        ["owner\n", "owner\n", "1\n", ""]
    );
    assert_eq!(stashes(&dir).unwrap().len(), 1);

    // out of its way: the rest of the owner's untracked files does not stop it
    sh(&dir, "rm new.txt");
    pop(&dir, &commit).unwrap();

    assert_eq!(
        ["new.txt", "own/file", "kept.txt"].map(|file| read(&dir, file)),
        ["new\n", "owner\n", "2\n"]
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_change_inside_a_submodule_is_nothing_to_stash() {
    let dir = changed_repo("submodule");

    sh(
        &dir,
        "git stash push -q -u && git stash drop -q && git init -q -b main inner && cd inner \
         && echo 1 > a && git add a && git commit -q -m 1 && cd .. && git add inner 2>/dev/null \
         && printf '[submodule \"inner\"]\\n\\tpath = inner\\n\\turl = ./inner\\n' > .gitmodules \
         && git add .gitmodules && git commit -q -m sub && echo 2 > inner/a",
    );

    assert!(sh(&dir, "git status --porcelain").contains("inner"));
    assert_eq!(push(&dir, "codehead: test"), Ok(None));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_list_git_does_not_give_is_not_an_empty_one() {
    let dir = changed_repo("unlisted");

    assert_eq!(stashes(&dir), Some(Vec::new()));

    std::fs::write(dir.join(".git/HEAD"), "broken").unwrap();

    assert_eq!(stashes(&dir), None);
    assert!(push(&dir, "codehead: test").unwrap_err().contains("did not list"));
    assert_eq!(read(&dir, "kept.txt").trim(), "2");

    let _ = std::fs::remove_dir_all(&dir);
}
