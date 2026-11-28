use super::*;
use crate::engine::checks::{Kind, Run, State};

fn green(tree: &str) -> Ledger {
    Ledger {
        tree: tree.into(),
        at: 1,
        runs: vec![Run {
            kind: Kind::Test,
            state: State::Pass,
            passed: Some(4),
            command: "cargo test".into(),
            ..Run::default()
        }],
        ..Ledger::default()
    }
}

#[test]
fn green_ledger_read_files_ship() {
    let ledger = green("t1");

    let gate = evaluate(Some(&ledger), Some("t1"), 0, Vec::new());

    assert!(!gate.blocked());
    assert_eq!(gate.items, Vec::<String>::new());
}

#[test]
fn red_check_stale_tree_and_unread_files_block() {
    let mut ledger = green("t1");

    ledger.runs[0].state = State::Fail;
    ledger.runs[0].failed = Some(1);

    let gate = evaluate(Some(&ledger), Some("t2"), 2, Vec::new());

    assert!(gate.blocked());
    assert_eq!(gate.items, ["checks stale", "tests ✗ 1/5", "2 unread files"]);
    assert_eq!(gate.summary(), "ship gate: checks stale · tests ✗ 1/5 · 2 unread files");
}

#[test]
fn override_holds_only_for_its_tree_and_items() {
    let mut ledger = green("t1");

    ledger.untested = vec!["src/a.rs".into()];
    ledger.overrides.push(Override {
        at: 1,
        by: "owner".into(),
        tree: "t1".into(),
        items: vec!["1 source file changed, 0 test change".into()],
    });

    assert!(!evaluate(Some(&ledger), Some("t1"), 0, Vec::new()).blocked());
    assert!(evaluate(Some(&ledger), Some("t1"), 1, Vec::new()).blocked());
    assert!(evaluate(Some(&ledger), Some("t9"), 0, Vec::new()).blocked());
}

#[test]
fn untested_needs_sources_and_0_test_files() {
    let sources = vec!["src/a.rs".to_string(), "README.md".to_string()];
    let with_test = vec!["src/a.rs".to_string(), "src/a_tests.rs".to_string()];

    assert_eq!(untested(&sources), ["src/a.rs"]);
    assert_eq!(untested(&with_test), Vec::<String>::new());
    assert_eq!(evaluate(None, None, 0, Vec::new()).items, ["checks never ran"]);
}

/// Test files by dir and name pattern; code whose name only contains `test` stays code.
#[test]
fn test_files_by_dir_and_name_not_by_substring() {
    let tests = [
        "tests/it.rs",
        "src/__tests__/a.ts",
        "src/a_test.go",
        "src/a_tests.rs",
        "web/a.test.ts",
        "web/a.spec.js",
        "py/test_a.py",
        "src/FooTest.java",
    ];
    let code = [
        "src/latest.rs",
        "src/inspect.ts",
        "src/attestation.rs",
        "src/contest/main.rs",
    ];

    assert!(tests.iter().all(|path| is_test(path)), "{tests:?}");
    assert!(!code.iter().any(|path| is_test(path)), "{code:?}");
}
