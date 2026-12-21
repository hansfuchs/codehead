use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;

use serde_json::json;

use super::action_task;
use crate::engine::sequences::{Library, Resolved, resolve};
use crate::engine::store;

fn git(dir: &Path, args: &[&str]) {
    let done = Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();

    assert!(
        done.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&done.stderr)
    );
}

/// A repo NAME on `main` with 1 commit and `origin/main` at it; COMMITS more on BRANCH (`main`:
/// none). Its sequence `ship`: build, then `do = ACT`.
fn repo(name: &str, branch: &str, commits: usize, act: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-sequence-action-{name}-{}", std::process::id()));
    let sequences = dir.join(".codehead/sequences");

    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&sequences).unwrap();
    std::fs::write(
        sequences.join("ship.toml"),
        format!("name = \"ship\"\n[[step]]\ntext = \"build\"\n[[step]]\ndo = \"{act}\"\n"),
    )
    .unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "start"]);
    git(&dir, &["update-ref", "refs/remotes/origin/main", "HEAD"]);

    if branch != "main" {
        git(&dir, &["checkout", "-qb", branch]);
    }

    for i in 0..commits {
        std::fs::write(dir.join(format!("parser{i}.rs")), "fn parse() {}\n").unwrap();
        git(&dir, &["add", "-A"]);
        git(&dir, &["commit", "-qm", "parser"]);
    }

    dir
}

/// The thread on DIR (saved: the ledger and the overrides are its files) and its action step.
fn action(dir: &Path) -> (store::Thread, Resolved) {
    let thread = store::Thread::new("ship it", "make the parser fast", dir, vec!["ada".into()]);

    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();

    let lib = Library::load(Some(dir));
    let nodes = resolve(lib.sequence("ship").unwrap(), &lib);

    (thread, nodes[1].clone())
}

#[test]
fn an_action_on_the_default_branch_or_with_0_commits_waits_with_why() {
    let main = repo("main", "main", 1, "draft-pr");
    let (thread, step) = action(&main);

    assert_eq!(
        action_task(&thread, &step, 0).unwrap_err(),
        "this thread works on main: a PR needs its own branch"
    );

    let empty = repo("empty", "feat-parser", 0, "draft-pr");
    let (thread, step) = action(&empty);

    assert_eq!(
        action_task(&thread, &step, 0).unwrap_err(),
        "0 commits ahead of main: commit the thread"
    );

    let _ = std::fs::remove_dir_all(&main);
    let _ = std::fs::remove_dir_all(&empty);
}

#[test]
fn the_ship_gate_holds_a_pr_on_unread_files_and_lets_a_draft_through_after_the_override() {
    let pr = repo("pr", "feat-parser", 1, "pr");
    let (thread, step) = action(&pr);

    assert_eq!(
        action_task(&thread, &step, 0).unwrap_err(),
        "ship gate: checks never ran · 1 unread file"
    );

    super::override_ship_gate(&thread, &step).unwrap();

    assert_eq!(
        action_task(&thread, &step, 0).map(|_| ()),
        Ok(()),
        "the owner's open anyway covers it"
    );

    let draft = repo("draft", "feat-parser", 2, "draft-pr");
    let (thread, step) = action(&draft);

    assert_eq!(
        action_task(&thread, &step, 0).unwrap_err(),
        "ship gate: checks never ran"
    );

    super::override_ship_gate(&thread, &step).unwrap();
    let (task, line) = action_task(&thread, &step, 0).unwrap();

    assert_eq!(line, "↑ open a draft PR · feat-parser → main · 2 commits");
    assert!(
        task.starts_with("Open a draft pull request (`--draft`) for the branch `feat-parser` against `main`."),
        "{task}"
    );
    assert!(
        task.contains("(codehead's evidence)"),
        "the PR body carries the override\n{task}"
    );

    let _ = std::fs::remove_dir_all(&pr);
    let _ = std::fs::remove_dir_all(&draft);
}

#[test]
fn an_action_that_cannot_go_out_sends_the_agent_nothing_and_skip_moves_past_it() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = repo("host", "main", 1, "draft-pr");
    let (thread, _) = action(&dir);
    let (harness_tx, _) = mpsc::channel();
    let mut host = super::super::tests::test_host(thread.id.clone(), harness_tx);

    host.cmd(&json!({"op": "flow_set", "agent": "ada", "flow": "ship"}))
        .unwrap();
    host.cmd(&json!({"op": "prompt", "text": "do it"})).unwrap();
    host.later.clear();
    host.cmd(&json!({"op": "flow_step", "agent": "ada"})).unwrap();
    let state = store::load(&thread.id).unwrap().sequence_of("ada").unwrap();

    assert!(host.later.is_empty(), "0 message to the agent: {:?}", host.later);
    assert_eq!(state.wait, Some(crate::engine::sequences::run::Wait::Action));

    let open = host.cmd(&json!({"op": "flow_answer", "agent": "ada", "choice": "open"}));

    assert_eq!(
        open.unwrap_err(),
        "open: only the ship gate can be overridden; try again, or skip"
    );

    host.cmd(&json!({"op": "flow_answer", "agent": "ada", "choice": "next"}))
        .unwrap();

    assert!(store::load(&thread.id).unwrap().sequence_of("ada").unwrap().finished);
    assert!(host.later.is_empty(), "skipped: 0 PR task");

    let _ = std::fs::remove_dir_all(&dir);

    drop(env_lock);
}
