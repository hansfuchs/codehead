use super::*;

#[test]
fn the_spec_example_parses_with_defaults() {
    let text = r#"
[bench.parse_large]
cmd = "target/release/app parse fixtures/big.json"
build = "cargo build --release"
paths = ["src/parser/**"]
metric = "time"
"#;

    let config = parse(text).unwrap();

    let bench = &config.bench["parse_large"];

    assert_eq!(bench.build, "cargo build --release");
    assert_eq!(bench.paths, vec!["src/parser/**".to_string()]);
    assert_eq!(bench.metric, Metric::Time);
    assert_eq!(config.threshold, 3.0);
    assert_eq!(config.runs_of(bench), 15);
    assert_eq!(config.remote_host(), None);
}

#[test]
fn a_bench_without_cmd_does_not_parse() {
    let error = parse("[bench.empty]\nbuild = \"make\"\n").unwrap_err();

    assert!(error.contains("missing field") || error.contains("0 cmd"), "{error}");
    assert!(parse("[bench.blank]\ncmd = \" \"\n").unwrap_err().contains("0 cmd"));
}

#[test]
fn render_round_trips() {
    let mut config = Config {
        bench_host: "ssh:bench-box".into(),
        threshold: 5.0,
        ..Config::default()
    };

    config.bench.insert(
        "size_release".into(),
        Bench {
            cmd: "stat -c %s target/release/app".into(),
            build: "cargo build --release".into(),
            paths: vec!["src/**".into(), "Cargo.lock".into()],
            metric: Metric::Size,
            runs: 2,
        },
    );

    let text = render(&config);

    assert_eq!(parse(&text).unwrap(), config);
    assert_eq!(config.remote_host(), Some("bench-box"));
}

#[test]
fn slugs_are_toml_keys() {
    assert_eq!(slug("Parse Large!"), "parse_large");
    assert_eq!(slug("--"), "bench");
    assert_eq!(slug("go test -bench ./..."), "go_test_bench");
}

#[test]
fn a_name_that_is_no_bare_key_survives_a_save() {
    let text = "[bench.\"parse.large file\"]\ncmd = \"true\"\n";
    let config = parse(text).unwrap();

    assert_eq!(parse(&render(&config)).unwrap(), config);
}
