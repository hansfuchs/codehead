use super::*;

#[test]
fn shell_reports_exit_code_and_both_streams() {
    let dir = std::env::temp_dir();

    let output = shell(&dir, "echo out; echo err >&2; exit 3", Duration::from_secs(10)).unwrap();

    assert_eq!(output.exit, Some(3));
    assert!(output.text.contains("out\n"));
    assert!(output.text.contains("err\n"));
    assert!(!output.passed());
}

#[test]
fn shell_kills_the_group_after_the_timeout() {
    let dir = std::env::temp_dir();

    let output = shell(&dir, "sleep 30 & sleep 30", Duration::from_millis(300)).unwrap();

    assert!(output.timed_out);
    assert_eq!(output.exit, None);
    assert!(output.seconds < 10.0);
}

#[test]
fn counts_sum_cargo_binaries_and_read_pytest_jest() {
    let cargo = "test result: ok. 400 passed; 0 failed; 1 ignored\ntest result: ok. 12 passed; 0 failed;\n";
    let pytest = "===== 3 failed, 41 passed in 2.10s =====";
    let jest = "Test Suites: 1 failed, 2 passed, 3 total\nTests:       1 failed, 9 passed, 10 total";
    let vitest = " Test Files  3 passed (3)\n      Tests  20 passed (20)";

    assert_eq!(counts(cargo), (Some(412), Some(0)));
    assert_eq!(counts(pytest), (Some(41), Some(3)));
    assert_eq!(counts(jest), (Some(9), Some(1)));
    assert_eq!(counts(vitest), (Some(20), None));
    assert_eq!(counts("ok  \texample.com/x\t0.1s"), (None, None));
}

#[test]
fn markers_name_changed_files_with_the_message_above() {
    let text = "warning: unused variable: `x`\n  --> src/a.rs:40:9\n   |\nerror[E0308]: mismatched types\n --> src/other.rs:3:1\n./src/b.ts:7:2 - error TS2322\n";
    let changed = vec!["src/a.rs".to_string(), "src/b.ts".to_string()];

    let found = markers(text, &changed);

    assert_eq!(found.len(), 2);
    assert_eq!(found[0].path, "src/a.rs");
    assert_eq!(found[0].line, 40);
    assert_eq!(found[0].text, "warning: unused variable: `x`");
    assert_eq!(found[1].path, "src/b.ts");
    assert_eq!(found[1].line, 7);
}

#[test]
fn skipped_tests_reach_the_output_through_the_skip_file() {
    let dir = std::env::temp_dir();
    let line = format!("echo bwrap >> \"${SKIPS_ENV}\"; echo 'bwrap 2' >> \"${SKIPS_ENV}\"; echo ok");

    let output = shell(&dir, &line, Duration::from_secs(10)).unwrap();

    assert!(output.passed(), "{}", output.text);
    assert_eq!(output.skips, ["bwrap", "bwrap 2"]);
}

#[test]
fn a_skip_file_link_reads_as_0_skips_and_every_skip_counts() {
    let dir = std::env::temp_dir();
    let secret = crate::infra::fixture::temp_dir("skips-secret").join("key");

    std::fs::write(&secret, "SECRET").unwrap();
    let planted = format!("ln -s '{}' \"${SKIPS_ENV}\"", secret.display());
    let many = format!("for i in $(seq 79); do echo skip >> \"${SKIPS_ENV}\"; done");

    let linked = shell(&dir, &planted, Duration::from_secs(10)).unwrap();
    let counted = shell(&dir, &many, Duration::from_secs(10)).unwrap();

    assert!(linked.skips.is_empty(), "{:?}", linked.skips);
    assert_eq!(linked.skipped, 0);
    assert_eq!(counted.skips.len(), 50);
    assert_eq!(counted.skipped, 79);
}
