use super::*;
use crate::domain::changes::rank::{Group, RFile};

fn git(dir: &Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();

    assert!(status.success(), "git {args:?}");
}

fn bench(paths: &[&str]) -> Bench {
    Bench {
        cmd: "true".into(),
        paths: paths.iter().map(|path| (*path).to_string()).collect(),
        ..Bench::default()
    }
}

fn config_of(benches: &[(&str, Bench)]) -> Config {
    let mut config = Config::default();

    for (name, bench) in benches {
        config.bench.insert((*name).to_string(), bench.clone());
    }

    config
}

fn group(title: &str, perf: bool, files: &[&str]) -> Group {
    Group {
        title: title.into(),
        why: String::new(),
        files: files
            .iter()
            .map(|path| RFile {
                path: (*path).to_string(),
                ..RFile::default()
            })
            .collect(),
        perf,
    }
}

#[test]
fn a_changed_file_that_matches_paths_makes_its_bench_due() {
    let config = config_of(&[("parser", bench(&["src/parser/**"])), ("ui", bench(&["src/ui/**"]))]);
    let changed = vec!["src/parser/lex.rs".to_string()];

    let found = due_of(Some(Ok(config)), &changed, &[], false);

    assert_eq!(found.names, ["parser"]);
    assert_eq!(found.perf, "");
}

#[test]
fn a_perf_group_makes_benches_without_paths_due_and_names_itself() {
    let config = config_of(&[("whole", bench(&[])), ("ui", bench(&["src/ui/**"]))]);
    let changed = vec!["src/cache.rs".to_string(), "README.md".to_string()];
    let groups = [
        group("Cache lookup", true, &["src/cache.rs"]),
        group("Docs", false, &["README.md"]),
    ];

    let found = due_of(Some(Ok(config)), &changed, &groups, false);

    assert_eq!(found.names, ["whole"]);
    assert_eq!(found.perf, "Cache lookup");
    assert_eq!(found.perf_files, ["src/cache.rs"]);
}

#[test]
fn a_perf_group_no_bench_covers_leaves_0_due_the_missing_bench_case() {
    let config = config_of(&[("ui", bench(&["src/ui/**"]))]);
    let changed = vec!["src/cache.rs".to_string()];
    let groups = [group("Cache lookup", true, &["src/cache.rs"])];

    let found = due_of(Some(Ok(config)), &changed, &groups, false);

    assert_eq!(found.names.len(), 0);
    assert_ne!(found.perf, "");
}

#[test]
fn the_performance_sequence_makes_every_bench_due() {
    let config = config_of(&[("a", bench(&["x/**"])), ("b", bench(&[]))]);

    let found = due_of(Some(Ok(config)), &["README.md".to_string()], &[], true);

    assert_eq!(found.names, ["a", "b"]);
    assert_eq!(found.perf, "the performance sequence");
}

#[test]
fn the_gate_wants_a_result_for_the_current_tree_and_blocks_a_regression() {
    let mut ledger = Ledger::default();

    record(
        &mut ledger,
        Outcome {
            name: "parser".into(),
            state: State::Fail,
            tree: "t1".into(),
            delta: 9.0,
            noise: 1.0,
            ..Outcome::default()
        },
    );

    let due = vec!["parser".to_string(), "size".to_string()];

    let now = gate_items(Some(&ledger), Some("t1"), &due);
    let later = gate_items(Some(&ledger), Some("t2"), &due);

    assert_eq!(now, ["bench ✗ parser +9.0 % ±1.0", "bench due: size"]);
    assert_eq!(later, ["bench due: parser", "bench due: size"]);
    assert_eq!(gate_items(None, None, &[]).len(), 0);
}

/// A git repo NAME with `src/lib.rs` = TEXT, not committed yet.
fn repo(name: &str, text: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-bench-{name}-{}", std::process::id()));

    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(dir.join("src")).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.email", "test@example.com"]);
    git(&dir, &["config", "user.name", "test"]);
    std::fs::write(dir.join("src/lib.rs"), text).unwrap();

    dir
}

#[test]
fn a_size_bench_runs_base_vs_branch_in_its_own_checkouts() {
    let _lock = crate::engine::ENV_LOCK.lock();
    let dir = repo("size", &"x".repeat(100));
    let id = format!("bench-size-{}", std::process::id());

    let mut config = Config::default();

    config.bench.insert(
        "size".into(),
        Bench {
            cmd: "wc -c < out.bin".into(),
            build: "cp src/lib.rs out.bin".into(),
            paths: vec!["src/**".into()],
            metric: super::super::Metric::Size,
            runs: 0,
        },
    );
    config::save(&dir, &config).unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "init"]);
    std::fs::write(dir.join("src/lib.rs"), "x".repeat(150)).unwrap();

    let tree = crate::engine::edits::tree(&dir).unwrap();

    run(&id, &dir, &["size".to_string()], &tree);

    let ledger = checks::load(&id).unwrap();
    let outcome = ledger.bench("size").unwrap();

    assert_eq!(outcome.state, State::Fail, "{outcome:?}");
    assert_eq!(outcome.base.mean, 100.0);
    assert_eq!(outcome.branch.mean, 150.0);
    assert_eq!(outcome.tree, tree);
    assert_eq!(ledger.bench_running, 0);
    assert_eq!(std::fs::read_to_string(dir.join("src/lib.rs")).unwrap().len(), 150);
    assert!(
        !dir.join("out.bin").exists(),
        "the bench never builds in the agent's worktree"
    );
}

#[test]
fn a_time_bench_with_hyperfine_finds_a_slower_branch() {
    if !crate::infra::paths::on_path("hyperfine") {
        return;
    }

    let _lock = crate::engine::ENV_LOCK.lock();
    let dir = repo("time", "0.01\n");
    let id = format!("bench-time-{}", std::process::id());
    let mut config = Config {
        runs: 4,
        ..Config::default()
    };

    config.bench.insert(
        "sleep".into(),
        Bench {
            cmd: "sleep $(cat src/lib.rs)".into(),
            paths: vec!["src/**".into()],
            ..Bench::default()
        },
    );
    config::save(&dir, &config).unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "init"]);

    // far slower: a loaded machine (the full suite) stretches the 10 ms base run to 300 ms
    std::fs::write(dir.join("src/lib.rs"), "0.8\n").unwrap();

    let tree = crate::engine::edits::tree(&dir).unwrap();

    run(&id, &dir, &["sleep".to_string()], &tree);

    let ledger = checks::load(&id).unwrap();
    let outcome = ledger.bench("sleep").unwrap();

    assert_eq!(outcome.state, State::Fail, "{outcome:?}");
    assert_eq!(outcome.base.count, 4);
    assert_eq!(outcome.branch.count, 4);
    assert!(outcome.delta > 100.0, "{outcome:?}");
}

#[test]
fn a_branch_worktree_of_a_gone_repo_at_the_same_path_is_made_anew() {
    let _lock = crate::engine::ENV_LOCK.lock();
    let id = format!("bench-gone-{}", std::process::id());

    let commit = |dir: &Path| {
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-q", "-m", "init"]);
        crate::engine::edits::tree(dir).unwrap()
    };

    let old = repo("gone", "old");
    let old_tree = commit(&old);

    checkout::branch(&old, &id, "HEAD", &old_tree).unwrap();

    // the same path again: a pid seen before in a sandbox, the data dir kept
    let dir = repo("gone", "new text");
    let tree = commit(&dir);

    let worktree = checkout::branch(&dir, &id, "HEAD", &tree).unwrap();

    assert_eq!(
        std::fs::read_to_string(worktree.join("src/lib.rs")).unwrap(),
        "new text"
    );
}

#[test]
fn a_base_bench_never_runs_the_build_of_another_bench() {
    let _lock = crate::engine::ENV_LOCK.lock();
    let dir = repo("shared-output", "x");
    let id = format!("bench-shared-{}", std::process::id());
    let mut config = Config::default();

    for (name, text) in [("one", "1"), ("three", "333")] {
        config.bench.insert(
            name.into(),
            Bench {
                cmd: "wc -c < out.bin".into(),
                build: format!("printf {text} > out.bin"),
                paths: vec!["src/**".into()],
                metric: super::super::Metric::Size,
                runs: 0,
            },
        );
    }

    config::save(&dir, &config).unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "init"]);
    std::fs::write(dir.join("src/lib.rs"), "y").unwrap();

    let tree = crate::engine::edits::tree(&dir).unwrap();

    run(&id, &dir, &["one".to_string(), "three".to_string()], &tree);
    run(&id, &dir, &["one".to_string()], &tree);

    let ledger = checks::load(&id).unwrap();

    assert_eq!(ledger.bench("one").unwrap().base.mean, 1.0);
    assert_eq!(ledger.bench("three").unwrap().base.mean, 3.0);
}
