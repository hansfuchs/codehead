use super::*;
use crate::engine::checks::{Marker, Run, State};

fn temp_repo(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-checks-notes-{name}-{}", std::process::id()));

    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Cargo.toml"), "[package]\n").unwrap();
    dir
}

/// 0 ledger of ID: a sandbox reuses pids, a data dir of an earlier run can hold one.
fn fresh(id: &str) {
    let _ = std::fs::remove_dir_all(crate::engine::store::thread_dir(id));
}

#[test]
fn lead_gets_the_candidates_once() {
    let _lock = crate::engine::ENV_LOCK.lock();
    let dir = temp_repo("nudge");
    let id = format!("notes-nudge-{}", std::process::id());

    fresh(&id);

    let first = nudge(&id, &dir).unwrap();
    let second = nudge(&id, &dir);

    assert!(first.contains("- test: `cargo test` (Cargo.toml)"));
    assert!(second.is_none());
}

#[test]
fn confirm_writes_only_the_given_kinds() {
    let dir = temp_repo("confirm");

    let reply = confirm(
        &dir,
        &serde_json::json!({"op": "checks", "checks": {"test": "cargo test", "types": ""}}),
    )
    .unwrap();

    let config = super::super::config::load(&dir).unwrap().unwrap();

    assert!(reply.contains("test `cargo test`"));
    assert_eq!(config.test, "cargo test");
    assert_eq!(config.types, "");
}

#[test]
fn red_note_goes_out_once_per_tree() {
    let _lock = crate::engine::ENV_LOCK.lock();
    let id = format!("notes-red-{}", std::process::id());

    fresh(&id);

    ledger::update(&id, |ledger| {
        ledger.tree = "t1".into();
        ledger.runs = vec![Run {
            kind: Kind::Lint,
            state: State::Fail,
            command: "cargo clippy".into(),
            markers: vec![Marker {
                path: "src/a.rs".into(),
                line: 3,
                text: "error: unused".into(),
            }],
            ..Run::default()
        }];
    });

    let first = red_note(&id).unwrap();
    let second = red_note(&id);

    assert!(first.contains("- lint ✗ `cargo clippy`"));
    assert!(first.contains("src/a.rs:3 error: unused"));
    assert!(second.is_none());
    assert!(review_section(&id).contains("lint ✗"));
}

#[test]
fn confirm_keeps_a_checks_file_that_does_not_parse() {
    let dir = temp_repo("broken");
    let file = super::super::config::path(&dir);

    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "test = \"cargo test\"\nlint = \n").unwrap();

    let answer = confirm(&dir, &serde_json::json!({"checks": {"types": "tsc"}}));

    assert!(answer.unwrap_err().contains("checks.toml"));
    assert!(std::fs::read_to_string(&file).unwrap().contains("cargo test"));
}
