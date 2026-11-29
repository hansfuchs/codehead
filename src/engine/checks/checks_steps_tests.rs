use super::*;

fn repo(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-checks-steps-{name}-{}", std::process::id()));

    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn kinds_resolve_from_checks_toml_commands_stay() {
    let dir = repo("resolve");
    let mut config = Config::default();

    config.set(Kind::Test, "echo test");
    config.set(Kind::Lint, "echo lint");
    super::super::config::save(&dir, &config).unwrap();

    assert_eq!(step_commands(&dir, "tests").unwrap(), ["echo test"]);
    assert_eq!(step_commands(&dir, "checks").unwrap(), ["echo test", "echo lint"]);
    assert_eq!(step_commands(&dir, "types").unwrap(), Vec::<String>::new());
    assert_eq!(step_commands(&dir, "just check").unwrap(), ["just check"]);
}

#[test]
fn kinds_need_confirmed_checks() {
    let dir = repo("unconfirmed");

    let error = step_commands(&dir, "checks").unwrap_err();

    assert!(error.contains("`thread` op `checks`"), "{error}");
}

#[test]
fn first_failure_stops_with_its_digest() {
    let dir = repo("run");
    let commands = vec![
        "true".to_string(),
        "echo 'error: boom'; exit 2".to_string(),
        "echo never".to_string(),
    ];

    let result = run_step(&dir, &commands, Duration::from_secs(10));

    assert!(!result.passed);
    assert_eq!(result.command, "echo 'error: boom'; exit 2");
    assert!(result.digest.contains("error: boom"));
    assert!(run_step(&dir, &["true".to_string()], Duration::from_secs(10)).passed);
}
