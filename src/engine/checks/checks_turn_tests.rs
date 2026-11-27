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
