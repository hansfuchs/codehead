use super::*;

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

fn repo(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-checks-turn-{name}-{}", std::process::id()));

    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(dir.join("src")).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.email", "test@example.com"]);
    git(&dir, &["config", "user.name", "test"]);
    std::fs::write(dir.join("src/lib.rs"), "fn a() {}\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "init"]);

    dir
}

#[test]
fn check_all_records_runs_untested_sources_and_the_base() {
    let _lock = crate::engine::ENV_LOCK.lock();
    let dir = repo("all");
    let id = format!("turn-test-all-{}", std::process::id());
    let mut config = Config::default();

    config.set(Kind::Test, "echo 'test result: ok. 3 passed; 0 failed'");
    config.set(Kind::Lint, "echo 'error: bad' ; echo ' --> src/lib.rs:2:1'; exit 1");
    super::super::config::save(&dir, &config).unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "checks"]);
    std::fs::write(dir.join("src/lib.rs"), "fn a() {}\nfn b() {}\n").unwrap();

    let tree = crate::engine::edits::tree(&dir).unwrap();

    check_all(&id, &dir, &tree);

    let ledger = ledger::load(&id).unwrap();

    assert_eq!(ledger.tree, tree);
    assert!(!ledger.unconfirmed);
    assert_eq!(ledger.run(Kind::Test).unwrap().passed, Some(3));
    assert_eq!(ledger.run(Kind::Lint).unwrap().state, State::Fail);
    assert_eq!(ledger.run(Kind::Lint).unwrap().markers[0].path, "src/lib.rs");
    assert_eq!(ledger.untested, ["src/lib.rs"]);
    assert_eq!(ledger.base.as_ref().unwrap().runs.len(), 2, "{:?}", ledger.base);
    assert_eq!(ledger.running, 0);
}

#[test]
fn unconfirmed_repo_runs_only_the_scanners() {
    let _lock = crate::engine::ENV_LOCK.lock();
    let dir = repo("unconfirmed");
    let id = format!("turn-test-unconfirmed-{}", std::process::id());
    let tree = crate::engine::edits::tree(&dir).unwrap();

    check_all(&id, &dir, &tree);

    let ledger = ledger::load(&id).unwrap();
    let kinds: Vec<Kind> = ledger.runs.iter().map(|run| run.kind).collect();

    assert!(ledger.unconfirmed);
    assert_eq!(kinds, [Kind::Secrets, Kind::Deps]);
    assert!(ledger.base.is_none());
}

/// A new test that passes on the branch and fails on the base's code → `repro ✓`.
#[test]
fn a_new_test_that_fails_on_the_base_is_a_repro() {
    let _lock = crate::engine::ENV_LOCK.lock();
    let dir = repo("repro");
    let id = format!("turn-test-repro-{}", std::process::id());
    let mut config = Config::default();

    config.set(Kind::Test, "sh tests/fix_test.sh");
    super::super::config::save(&dir, &config).unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "checks"]);
    std::fs::create_dir_all(dir.join("tests")).unwrap();
    std::fs::write(
        dir.join("tests/fix_test.sh"),
        "if grep -q fixed src/lib.rs; then echo '1 passed'; else echo '1 failed'; exit 1; fi\n",
    )
    .unwrap();
    std::fs::write(dir.join("src/lib.rs"), "fn a() {} // fixed\n").unwrap();

    let tree = crate::engine::edits::tree(&dir).unwrap();

    check_all(&id, &dir, &tree);

    let ledger = ledger::load(&id).unwrap();

    assert_eq!(ledger.run(Kind::Test).unwrap().state, State::Pass);
    assert_eq!(
        ledger.repro.as_ref().map(|run| run.state),
        Some(State::Fail),
        "{:?}",
        ledger.repro
    );
    assert!(ledger.row().contains("repro ✓"), "{}", ledger.row());
}

/// A test file that is a symlink (to a key outside): 0 copy into the base worktree, the repro says why.
#[test]
fn a_symlinked_test_file_never_reaches_the_base() {
    let _lock = crate::engine::ENV_LOCK.lock();
    let dir = repo("repro-link");
    let secret = std::env::temp_dir().join(format!("codehead-repro-secret-{}", std::process::id()));

    std::fs::write(&secret, "SECRET").unwrap();
    std::os::unix::fs::symlink(&secret, dir.join("x_test.rs")).unwrap();
    let commit = base::commit(&dir).unwrap();

    let run = base::repro(&dir, &commit, &["x_test.rs".to_string()], |_| Run::default());

    assert!(run.unwrap_err().contains("not a regular file"));

    let _ = std::fs::remove_file(&secret);
}

#[test]
fn a_round_logs_its_start_and_its_end_for_the_chat() {
    let _lock = crate::engine::ENV_LOCK.lock();
    let dir = repo("events");
    let id = format!("turn-test-events-{}", std::process::id());
    let mut config = Config::default();

    config.set(Kind::Lint, "echo 'error: bad' ; echo ' --> src/lib.rs:2:1'; exit 1");
    super::super::config::save(&dir, &config).unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "checks"]);

    let tree = crate::engine::edits::tree(&dir).unwrap();

    check_all(&id, &dir, &tree);

    let rounds: Vec<_> = crate::engine::store::events(&id)
        .into_iter()
        .filter_map(|event| match event.kind {
            StoreKind::Checks { running, runs, .. } => Some((running, runs)),
            _ => None,
        })
        .collect();

    assert_eq!(rounds.len(), 2, "{rounds:?}");
    assert_eq!(rounds[0].0, [Kind::Lint]);
    assert_eq!(rounds[1].1[0].state, State::Fail);
    assert_eq!(rounds[1].1[0].causes[0].title, "bad");
}

#[test]
fn an_edited_command_runs_on_the_base_again() {
    let _lock = crate::engine::ENV_LOCK.lock();
    let dir = repo("edited");
    let id = format!("turn-test-edited-{}", std::process::id());
    let commit = crate::infra::git::stdout(&dir, &["rev-parse", "HEAD"]).unwrap();
    let mut config = Config::default();

    let base = |config: &Config| {
        base_runs(&id, &dir, commit.trim(), config);

        ledger::load(&id).unwrap().base.unwrap().runs
    };

    config.set(Kind::Lint, "exit 1");

    assert_eq!(base(&config)[0].exit, Some(1));

    config.set(Kind::Lint, "true");

    assert_eq!(base(&config)[0].state, State::Pass);
}

#[test]
fn a_base_run_without_its_tool_is_not_kept() {
    let _lock = crate::engine::ENV_LOCK.lock();
    let dir = repo("no-tool");
    let commit = crate::infra::git::stdout(&dir, &["rev-parse", "HEAD"]).unwrap();
    let mut config = Config::default();

    config.set(Kind::Lint, "lint");

    let ended = |exit: i32| {
        let run = Run {
            exit: Some(exit),
            ..Run::default()
        };

        base::runs(&dir, commit.trim(), &config, |_| vec![run.clone()]).runs[0].exit
    };

    assert_eq!(ended(127), Some(127));
    assert_eq!(ended(1), Some(1), "ran again");
    assert_eq!(ended(0), Some(1), "a real result is kept");
}
