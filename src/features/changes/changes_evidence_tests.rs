use super::*;
use crate::engine::checks::{Kind, Marker, Run, State};
use crate::features::changes::tests_support::{draw, ship, test_view};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// A git checkout with 1 changed file and its ledger: `tests_pass` decides the tests' state.
fn view_with_ledger(name: &str, tests_pass: bool) -> View {
    let dir = std::env::temp_dir().join(format!("codehead-evidence-{name}-{}", std::process::id()));

    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .arg("-C")
            .arg(&dir)
            .args(args)
            .output()
            .unwrap();
    };

    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    git(&["init", "-q"]);
    std::fs::write(dir.join("a.rs"), "fn a() {}\n").unwrap();

    let tree = crate::engine::edits::tree(&dir).unwrap();
    let mut view = test_view();

    view.dir = dir;
    view.id = format!("evidence-{name}-{}", std::process::id());

    // a sandbox reuses pids: a data dir of an earlier run can hold this ledger
    let _ = std::fs::remove_dir_all(crate::engine::store::thread_dir(&view.id));

    view.evidence.gate_off = false;
    view.branch_override = Some("task/x".into());

    crate::engine::checks::ledger_for_tests(&view.id, |ledger| {
        ledger.tree = tree;
        ledger.at = 1;
        ledger.runs = vec![Run {
            kind: Kind::Test,
            state: if tests_pass { State::Pass } else { State::Fail },
            passed: Some(41),
            failed: Some(u64::from(!tests_pass)),
            command: "cargo test".into(),
            markers: vec![Marker {
                path: "src/a.rs".into(),
                line: 11,
                text: "panicked".into(),
            }],
            ..Run::default()
        }];
    });

    for file in view.changes.files.clone() {
        view.marks.insert(file.path.clone(), file.hash);
    }

    view
}

#[test]
fn summary_row_shows_the_ledger_and_the_file_head_its_marker() {
    let mut view = view_with_ledger("row", false);

    view.poll();

    let all = draw(&mut view, 140, 30).join("\n");

    assert!(all.contains("tests ✗ 1/42"), "{all}");
    assert!(all.contains("src/a.rs ✗1"), "{all}");
}

#[test]
fn red_ledger_asks_before_a_push_and_the_yes_logs_the_override() {
    let mut view = view_with_ledger("gate", false);

    let act = ship(&mut view, "ship: commit, push, PR, review, CI green");

    assert!(matches!(act, Act::None));

    let Some(Modal::Confirm { question, .. }) = &view.modal_state.modal else {
        panic!("0 gate question");
    };

    assert!(question.starts_with("ship gate: tests ✗ 1/42."), "{question}");

    let act = view.confirm(true);

    let ledger = crate::engine::checks::load(&view.id).unwrap();

    assert!(matches!(act, Act::Task(task) if task.contains("**Shipped with an override** by owner: tests ✗ 1/42")));
    assert_eq!(ledger.overrides.len(), 1);
}

#[test]
fn green_ledger_and_read_files_ship_at_once() {
    let mut view = view_with_ledger("green", true);

    let act = ship(&mut view, "ship: commit, push, PR, review, CI green");

    assert!(matches!(act, Act::Task(task) if task.contains("| tests | ✓ 41 | `cargo test` |")));
    assert!(view.modal_state.modal.is_none());
}

/// VIEW's repo gets a confirmed bench `parse` over `*.rs`; its result on the current tree is
/// 9 % slower (STATE decides the verdict).
fn with_bench(view: &View, state: State) {
    let mut config = crate::engine::bench::Config::default();

    config.bench.insert(
        "parse".into(),
        crate::engine::bench::Bench {
            cmd: "true".into(),
            paths: vec!["*.rs".into()],
            ..crate::engine::bench::Bench::default()
        },
    );
    std::fs::create_dir_all(view.dir.join(".codehead")).unwrap();
    std::fs::write(view.dir.join(".codehead/bench.toml"), toml::to_string(&config).unwrap()).unwrap();

    let tree = crate::engine::edits::tree(&view.dir).unwrap();

    crate::engine::checks::ledger_for_tests(&view.id, |ledger| {
        ledger.tree.clone_from(&tree);
        ledger.benches = vec![crate::engine::bench::Outcome {
            name: "parse".into(),
            command: "true".into(),
            state,
            tree,
            delta: 9.0,
            noise: 1.0,
            ..crate::engine::bench::Outcome::default()
        }];
    });
}

#[test]
fn a_bench_regression_shows_in_the_row_and_blocks_ship() {
    let mut view = view_with_ledger("bench-red", true);

    with_bench(&view, State::Fail);
    view.poll();

    let all = draw(&mut view, 160, 30).join("\n");

    let act = ship(&mut view, "ship: commit, push, PR, review, CI green");

    assert!(all.contains("bench ✗ parse +9.0 % ±1.0"), "{all}");
    assert!(matches!(act, Act::None));

    let Some(Modal::Confirm { question, .. }) = &view.modal_state.modal else {
        panic!("0 gate question");
    };

    assert!(question.contains("bench ✗ parse +9.0 % ±1.0"), "{question}");
}

#[test]
fn a_bench_within_the_noise_ships_and_the_pr_body_gets_its_table() {
    let mut view = view_with_ledger("bench-green", true);

    with_bench(&view, State::Pass);

    let act = ship(&mut view, "ship: commit, push, PR, review, CI green");

    assert!(
        matches!(&act, Act::Task(task) if task.contains("### Benchmarks") && task.contains("| `parse` time |")),
        "{act:?}"
    );
}

#[test]
fn b_without_bench_toml_says_what_to_do() {
    let mut view = view_with_ledger("bench-key", true);

    let key = KeyEvent::new(KeyCode::Char('B'), KeyModifiers::SHIFT);

    let act = view.key(key);

    assert!(
        matches!(&act, Act::Toast(text) if text.contains("bench.toml")),
        "{act:?}"
    );
}
