use crate::infra::fixture::sh;
use std::process::Command;

use std::path::{Path, PathBuf};

use super::last_turn;
use crate::engine::edits::{self, Steps};

/// An agent's turn edits a file and adds 1: `> undo` puts both back (0 other file rewritten) and
/// keeps the files before in a ref; the same turn is never undone twice.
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
    edits::turn_end(&id, &dir, "ada", true, Steps::default());

    let done = last_turn(&id, &dir, |_| false);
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

    assert!(last_turn(&id, &dir, |_| false).unwrap_err().contains("0 agent turn"));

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
    edits::turn_end(&id, &dir, "ada", true, Steps::default());

    let done = last_turn(&id, &dir, |_| false);

    assert!(done.is_ok(), "{done:?}");
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "one\n");
    assert!(!dir.join("new.txt").exists());

    let _ = std::fs::remove_dir_all(&repo);
}

/// A repo with FILES (name, text) committed, and the id of a thread in it.
fn repo(tag: &str, files: &[(&str, &str)]) -> (String, PathBuf) {
    let id = format!("undo-{tag}-{}", std::process::id());
    let dir = crate::infra::fixture::temp_dir(&id).canonicalize().unwrap();

    std::fs::create_dir_all(crate::engine::store::thread_dir(&id)).unwrap();

    for (name, text) in files {
        std::fs::write(dir.join(name), text).unwrap();
    }

    sh(&dir, "git init -q && git add -A && git commit -qm init");

    (id, dir)
}

/// The text FROM of FILE becomes TO, as an agent's edit tool does it.
fn agent_edits(steps: &mut Steps, file: &Path, from: &str, to: &str) {
    steps.begin(file.parent().unwrap(), &[file.to_path_buf()]);
    replace(file, from, to);
    steps.ended(file);
}

fn replace(file: &Path, from: &str, to: &str) {
    let text = std::fs::read_to_string(file).unwrap_or_default();

    std::fs::write(file, text.replacen(from, to, 1)).unwrap();
}

const LINES: &str = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";

/// The owner saves lines in a file between 2 edits of the agent, and after the turn: both stay.
#[test]
fn undo_keeps_what_the_owner_saved_meanwhile() {
    let (id, dir) = repo("between", &[("a.txt", LINES)]);
    let file = dir.join("a.txt");
    let mut steps = Steps::default();

    edits::turn_start(&id, &dir, "ada", false);
    agent_edits(&mut steps, &file, "1\n", "agent 1\n");
    replace(&file, "5\n", "owner 5\n");
    agent_edits(&mut steps, &file, "9\n", "agent 9\n");
    edits::turn_end(&id, &dir, "ada", true, steps);
    replace(&file, "3\n", "owner 3\n");

    let done = last_turn(&id, &dir, |_| true);

    assert!(done.is_ok(), "{done:?}");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "1\n2\nowner 3\n4\nowner 5\n6\n7\n8\n9\n"
    );
}

/// The owner changed a line the agent wrote: that file stays as it is and is named, the others go
/// back. A file the agent has no edit of stays too once the owner typed here.
#[test]
fn undo_names_the_files_it_leaves() {
    let (id, dir) = repo("left", &[("a.txt", LINES), ("b.txt", LINES), ("own.txt", LINES)]);
    let mut steps = Steps::default();

    edits::turn_start(&id, &dir, "ada", false);
    agent_edits(&mut steps, &dir.join("a.txt"), "4\n", "agent 4\n");
    agent_edits(&mut steps, &dir.join("b.txt"), "4\n", "agent 4\n");
    agent_edits(&mut steps, &dir.join("new.txt"), "", "agent\n");
    replace(&dir.join("own.txt"), "4\n", "owner 4\n");
    edits::turn_end(&id, &dir, "ada", true, steps);
    replace(&dir.join("a.txt"), "agent 4\n", "owner 4\n");

    let done = last_turn(&id, &dir, |_| true).unwrap();
    let text = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();

    assert!(done.contains("a.txt, own.txt"), "{done}");
    assert!(text("a.txt").contains("owner 4\n") && text("own.txt").contains("owner 4\n"));
    assert_eq!(text("b.txt"), LINES);
    assert!(!dir.join("new.txt").exists());
}

/// 0 edit is known (a command wrote the file) and the owner did not type here: lines saved after
/// the turn stay all the same.
#[test]
fn undo_of_a_command_keeps_later_lines() {
    let (id, dir) = repo("command", &[("a.txt", LINES)]);
    let file = dir.join("a.txt");

    edits::turn_start(&id, &dir, "ada", false);
    replace(&file, "1\n", "agent 1\n");
    edits::turn_end(&id, &dir, "ada", true, Steps::default());
    replace(&file, "9\n", "owner 9\n");

    let done = last_turn(&id, &dir, |_| false);

    assert!(done.is_ok(), "{done:?}");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "1\n2\n3\n4\n5\n6\n7\n8\nowner 9\n"
    );
}

/// A formatter ran over a file the agent edited: its lines are in 0 edit of the agent, so they stay
/// and the answer says so.
#[test]
fn undo_names_the_file_a_command_changed_too() {
    let (id, dir) = repo("formatter", &[("a.txt", LINES), ("b.txt", LINES)]);
    let file = dir.join("a.txt");
    let mut steps = Steps::default();

    edits::turn_start(&id, &dir, "ada", false);
    agent_edits(&mut steps, &file, "1\n", "agent 1\n");
    agent_edits(&mut steps, &dir.join("b.txt"), "1\n", "agent 1\n");
    replace(&file, "9\n", "formatted 9\n");
    edits::turn_end(&id, &dir, "ada", true, steps);

    let done = last_turn(&id, &dir, |_| false).unwrap();

    assert!(done.contains("stay in: a.txt ·"), "{done}");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "1\n2\n3\n4\n5\n6\n7\n8\nformatted 9\n"
    );
}
