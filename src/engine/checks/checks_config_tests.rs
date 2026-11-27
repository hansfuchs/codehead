use super::*;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-checks-config-{name}-{}", std::process::id()));

    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn saved_config_loads_back_with_empty_kinds() {
    let dir = temp_dir("roundtrip");
    let mut config = Config {
        timeout: 12,
        ..Config::default()
    };

    config.set(Kind::Test, "cargo test --locked");
    config.set(Kind::Format, "cargo fmt --check");
    save(&dir, &config).unwrap();

    let loaded = load(&dir).unwrap().unwrap();

    assert_eq!(loaded, config);
    assert_eq!(
        loaded.commands(),
        vec![
            (Kind::Test, "cargo test --locked".to_string()),
            (Kind::Format, "cargo fmt --check".to_string())
        ]
    );
}

#[test]
fn missing_file_is_none_and_broken_file_is_an_error() {
    let dir = temp_dir("missing");

    assert!(load(&dir).is_none());

    std::fs::create_dir_all(dir.join(".codehead")).unwrap();
    std::fs::write(path(&dir), "[checks\n").unwrap();

    let loaded = load(&dir).unwrap();

    assert!(loaded.is_err());
}

#[test]
fn quotes_in_commands_survive() {
    let dir = temp_dir("quotes");
    let mut config = Config::default();

    config.set(Kind::Format, r#"test -z "$(gofmt -l .)""#);
    save(&dir, &config).unwrap();

    let loaded = load(&dir).unwrap().unwrap();

    assert_eq!(loaded.format, r#"test -z "$(gofmt -l .)""#);
    assert_eq!(loaded.timeout, 30);
}
