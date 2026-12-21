use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::*;
use crate::infra::fixture::sh;

const LONG: &str = "// one\n// two\nfn main() {}\n";

fn repo(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-comments-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    sh(
        &dir,
        "git init -q && git config user.email t@t && git config user.name t && echo x > a.txt && git add -A && git commit -qm init",
    );
    dir
}

fn tree(dir: &Path) -> String {
    crate::engine::edits::tree(dir).unwrap()
}

/// What the agent's edit tools wrote in 1 turn.
#[derive(Default)]
struct Own(HashMap<String, HashSet<String>>);

impl Own {
    /// The agent writes TEXT to PATH in DIR with an edit tool: its lines count as its own.
    fn write(&mut self, dir: &Path, path: &str, text: &str) {
        std::fs::write(dir.join(path), text).unwrap();
        self.0
            .entry(path.to_string())
            .or_default()
            .extend(text.lines().map(|line| line.trim().to_string()));
    }
}

/// The agent's turn from FROM to the worktree now.
fn turn_end(dir: &Path, from: &str, memory: &mut Memory, own: Own) -> Option<String> {
    let to = tree(dir);
    let turn = Turn {
        dir,
        from,
        to: &to,
        agent: "ada",
        own: own.0,
    };

    after_turn(&turn, memory, Mode::Note)
}

#[test]
fn the_agent_hears_of_a_long_comment_once_and_the_owner_sees_it_kept() {
    let dir = repo("once");
    let mut memory = Memory::default();
    let start = tree(&dir);
    let mut own = Own::default();

    own.write(&dir, "a.rs", LONG);

    let summary = turn_end(&dir, &start, &mut memory, own);
    let note = memory.take_note("ada").unwrap();

    assert_eq!(summary.as_deref(), Some("comments: long: a.rs:1 (2 lines)"));
    assert!(note.contains("- a.rs:1: 2 lines"), "{note}");
    assert!(note.contains("Do not report it."), "{note}");

    // the code under it changes: the same comment, 0 new ask
    let next = tree(&dir);
    let mut own = Own::default();

    own.write(&dir, "a.rs", "// one\n// two\nfn other() {}\n");

    let kept = turn_end(&dir, &next, &mut memory, own);

    assert_eq!(kept.as_deref(), Some("comments: kept long a.rs:1"));
    assert_eq!(turn_end(&dir, &tree(&dir), &mut memory, Own::default()), None);
    assert_eq!(memory.take_note("ada"), None);

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_moved_or_restored_comment_is_not_the_agents() {
    let dir = repo("moved");

    std::fs::write(dir.join("a.rs"), LONG).unwrap();
    sh(
        &dir,
        "git add -A && git commit -qm long && git rm -q a.rs && git commit -qm gone",
    );

    let mut memory = Memory::default();
    let start = tree(&dir);
    let mut own = Own::default();

    own.write(&dir, "a.rs", LONG);

    assert_eq!(turn_end(&dir, &start, &mut memory, own), None);

    std::fs::write(dir.join("b.rs"), "fn b() {}\n").unwrap();
    sh(&dir, "git add -A && git commit -qm b");

    let start = tree(&dir);
    let mut own = Own::default();

    std::fs::remove_file(dir.join("a.rs")).unwrap();
    own.write(&dir, "b.rs", "// one\n// two\nfn b() {}\n");

    assert_eq!(turn_end(&dir, &start, &mut memory, own), None);

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_line_added_to_a_restored_comment_is_the_agents() {
    let dir = repo("grown");

    std::fs::write(dir.join("a.rs"), "// Returns the value.\nfn c() {}\n").unwrap();
    sh(&dir, "git add -A && git commit -qm one");

    let mut memory = Memory::default();
    let start = tree(&dir);
    let mut own = Own::default();

    own.write(
        &dir,
        "a.rs",
        "// Returns the value.\n// It is cached for 5 minutes because the API is slow.\nfn c() {}\n",
    );

    assert_eq!(
        turn_end(&dir, &start, &mut memory, own).as_deref(),
        Some("comments: long: a.rs:2 (2 lines)")
    );

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_owners_comments_during_the_turn_are_not_the_agents() {
    let dir = repo("owner");

    std::fs::write(dir.join("b.rs"), "fn b() {}\n").unwrap();
    sh(&dir, "git add -A && git commit -qm b");

    let mut memory = Memory::default();
    let start = tree(&dir);
    let mut own = Own::default();

    // the owner writes a long comment in a file of their own and in the agent's file
    std::fs::write(dir.join("a.rs"), LONG).unwrap();
    own.write(&dir, "b.rs", "fn b() {}\nfn c() {}\n");
    std::fs::write(dir.join("b.rs"), "// one\n// two\nfn b() {}\nfn c() {}\n").unwrap();

    // a shell edit of the agent (`sed -i`) is no edit tool's: unknown whose, 0 ask
    sh(&dir, "printf '// three\\n// four\\nfn d() {}\\n' > d.rs");

    assert_eq!(turn_end(&dir, &start, &mut memory, own), None);

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_reworded_line_of_an_old_long_comment_is_no_new_comment() {
    let dir = repo("reworded");

    std::fs::write(dir.join("a.rs"), LONG).unwrap();
    sh(&dir, "git add -A && git commit -qm long");

    let mut memory = Memory::default();
    let start = tree(&dir);
    let mut own = Own::default();

    own.write(&dir, "a.rs", "// one\n// two, reworded\nfn main() {}\n");

    assert_eq!(turn_end(&dir, &start, &mut memory, own), None);

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn many_long_comments_go_to_the_owner_only() {
    let dir = repo("bulk");
    let mut memory = Memory::default();
    let start = tree(&dir);
    let mut own = Own::default();

    for i in 0..21 {
        own.write(&dir, &format!("f{i}.rs"), LONG);
    }

    let summary = turn_end(&dir, &start, &mut memory, own).unwrap();

    assert!(summary.contains("21 long comments, too many to ask about"), "{summary}");
    assert_eq!(memory.take_note("ada"), None);

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn mode_off_checks_nothing() {
    let dir = repo("off");
    let mut memory = Memory::default();
    let start = tree(&dir);
    let mut own = Own::default();

    own.write(&dir, "a.rs", LONG);

    let to = tree(&dir);
    let turn = Turn {
        dir: &dir,
        from: &start,
        to: &to,
        agent: "ada",
        own: own.0,
    };

    assert_eq!(after_turn(&turn, &mut memory, Mode::Off), None);

    let _ = std::fs::remove_dir_all(dir);
}
