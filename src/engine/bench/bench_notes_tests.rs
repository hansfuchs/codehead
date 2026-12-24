use super::*;

fn repo(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-bench-notes-{name}-{}", std::process::id()));

    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();

    dir
}

#[test]
fn confirm_merges_benches_and_null_removes_one() {
    let dir = repo("confirm");

    let first = serde_json::json!({"bench": {
        "Parse Large": {"cmd": "target/release/x big.json", "build": "cargo build --release", "paths": ["src/parser/**"]},
        "size": {"cmd": "stat -c %s target/release/x", "metric": "size"}
    }, "bench_host": "ssh:box"});

    let written = confirm(&dir, &first).unwrap();

    let config = config::load(&dir).unwrap().unwrap();

    assert!(written.contains("parse_large, size"), "{written}");
    assert_eq!(config.bench["parse_large"].paths, ["src/parser/**"]);
    assert_eq!(config.bench["size"].metric, Metric::Size);
    assert_eq!(config.remote_host(), Some("box"));

    confirm(&dir, &serde_json::json!({"bench": {"size": null}})).unwrap();

    let config = config::load(&dir).unwrap().unwrap();

    assert_eq!(config.bench.keys().collect::<Vec<_>>(), ["parse_large"]);
}

#[test]
fn confirm_refuses_a_bench_without_cmd_or_with_an_unknown_metric() {
    let dir = repo("refuse");

    let no_cmd = confirm(&dir, &serde_json::json!({"bench": {"x": {"build": "make"}}}));
    let bad_metric = confirm(
        &dir,
        &serde_json::json!({"bench": {"x": {"cmd": "true", "metric": "speed"}}}),
    );

    assert!(no_cmd.unwrap_err().contains("0 cmd"));
    assert!(bad_metric.unwrap_err().contains("metric speed"));
    assert!(!config::path(&dir).exists());
}

#[test]
fn an_empty_object_confirms_0_benches() {
    let dir = repo("none");

    confirm(&dir, &serde_json::json!({"bench": {}})).unwrap();

    let config = config::load(&dir).unwrap().unwrap();

    assert!(config.bench.is_empty());
}

#[test]
fn the_missing_bench_note_asks_the_owner_first_and_names_the_bottom_layer() {
    let note = missing_note("group Parser hot loop", &["src/parser.rs".to_string()]);

    assert!(note.contains("src/parser.rs"));
    assert!(note.contains("@owner"));
    assert!(note.contains("bottom layer"));
}

#[test]
fn confirm_keeps_a_bench_file_that_does_not_parse() {
    let dir = repo("broken");
    let file = config::path(&dir);

    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "[bench.parse]\ncmd = \n").unwrap();

    let answer = confirm(&dir, &serde_json::json!({"bench": {"x": {"cmd": "true"}}}));

    assert!(answer.unwrap_err().contains("bench.toml"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "[bench.parse]\ncmd = \n");
}

#[test]
fn two_red_benches_of_different_trees_are_told_once() {
    let _lock = crate::engine::ENV_LOCK.lock();
    let id = format!("bench-told-{}", std::process::id());

    let red = |name: &str, tree: &str| super::super::Outcome {
        name: name.into(),
        tree: tree.into(),
        state: State::Fail,
        ..Default::default()
    };

    checks::ledger_update(&id, |ledger| {
        ledger.benches = vec![red("parse", "t1"), red("draw", "t2")];
    });

    let first = regression_note(&id, &checks::load(&id).unwrap());
    let second = regression_note(&id, &checks::load(&id).unwrap());

    checks::ledger_update(&id, |ledger| ledger.benches[1].tree = "t3".into());

    let third = regression_note(&id, &checks::load(&id).unwrap()).unwrap();

    assert!(first.is_some());
    assert_eq!(second, None);
    assert_eq!(third.lines().count(), 2, "{third}");
}
