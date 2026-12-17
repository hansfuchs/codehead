use super::*;
use kinds::{Verdict, check_command, verdict};

const FAILED_OUTPUT: &str = "running 12 tests\ntest chat::folds ... ok\ntest chat::kinds ... FAILED\ntest chat::rows ... FAILED\n\nfailures:\n\n---- chat::kinds stdout ----\nthread 'chat::kinds' panicked at src/kinds.rs:9:5\n\ntest result: FAILED. 10 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out";
const PASSED_OUTPUT: &str =
    "running 12 tests\n\ntest result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out";

fn bash(command: &str) -> Call {
    Call {
        id: "1".into(),
        name: "Bash".into(),
        input: json!({"command": command}),
        output: None,
        facts: kinds::Facts::default(),
    }
}

fn call(thread: &mut Thread, id: &str, name: &str, input: serde_json::Value, ok: bool, output: &str) {
    thread.push(&event_of(
        Some("ada"),
        Kind::Tool {
            id: id.into(),
            name: name.into(),
            input,
        },
    ));
    thread.push(&event_of(
        Some("ada"),
        Kind::ToolResult {
            id: id.into(),
            ok,
            output: output.into(),
        },
    ));
}

fn dump(thread: &Thread, look: Look) -> String {
    text(&draw(
        thread,
        look,
        70,
        &Colors::new(),
        &[],
        &Fold {
            runs: &HashSet::new(),
            all_runs: false,
            thoughts: Thoughts::Hidden,
            open_thoughts: &HashSet::new(),
            all_thoughts: false,
        },
        &Picker::default(),
    ))
}

#[test]
fn a_check_is_the_runner_in_a_command_line() {
    let check = |command: &str| check_command(&bash(command));

    assert_eq!(
        check("cd /repo && cargo test --test tidy 2>&1 | tail -20").as_deref(),
        Some("cargo test --test tidy 2>&1")
    );
    assert_eq!(check("TIDY_FIX=1 just check").as_deref(), Some("just check"));
    assert_eq!(check("pnpm run lint").as_deref(), Some("pnpm run lint"));
    assert_eq!(check("uv run pytest -q").as_deref(), Some("uv run pytest -q"));
    assert_eq!(check("ls src && git status"), None);
    assert_eq!(check("cargo add serde"), None);
}

#[test]
fn a_verdict_reads_the_counts_of_the_output() {
    let ended = |ok: bool, output: &str| {
        verdict(&Call {
            output: Some((ok, output.into())),
            ..bash("cargo test")
        })
    };

    assert_eq!(
        ended(false, FAILED_OUTPUT),
        (Verdict::Failed, "2 of 12 tests failed".into())
    );
    assert_eq!(ended(true, PASSED_OUTPUT), (Verdict::Passed, "12 tests passed".into()));

    // `| tail` hides the exit code: the counts still say failed
    assert_eq!(ended(true, FAILED_OUTPUT).0, Verdict::Failed);
    assert_eq!(
        ended(false, "error[E0308]: mismatched types\nerror: could not compile `x`"),
        (Verdict::Failed, "1 error".into())
    );
    assert_eq!(
        ended(true, "=== 1 failed, 5 passed in 0.2s ==="),
        (Verdict::Failed, "1 of 6 tests failed".into())
    );
    assert_eq!(verdict(&bash("cargo test")), (Verdict::Pending, "runs".into()));
}

/// A turn that ends before its check does (esc, a crash): the row says so, 0 `runs` for good.
#[test]
fn a_check_cut_off_by_the_turns_end_reads_interrupted() {
    let mut thread = Thread::default();

    thread.push(&event_of(Some("ada"), Kind::TurnStart));
    thread.push(&event_of(
        Some("ada"),
        Kind::Tool {
            id: "1".into(),
            name: "Bash".into(),
            input: json!({"command": "cargo test"}),
        },
    ));

    assert!(dump(&thread, Look::Lines).contains("cargo test: runs"));

    thread.push(&event_of(
        Some("ada"),
        Kind::TurnEnd {
            cost: 0.0,
            input: 0,
            output: 0,
            cache_read: 0,
            cache_write: 0,
            ctx: 0,
            window: 0,
            ms: 0,
            error: None,
        },
    ));

    let dump = dump(&thread, Look::Lines);

    assert!(dump.contains("cargo test: interrupted"), "{dump}");
}

#[test]
fn a_run_splits_where_the_kind_of_work_changes() {
    let mut thread = Thread::default();

    thread.push(&event_of(Some("ada"), Kind::TurnStart));
    call(&mut thread, "1", "Read", json!({"file_path": "src/rows.rs"}), true, "");
    call(&mut thread, "2", "Grep", json!({"pattern": "peek"}), true, "");
    call(
        &mut thread,
        "3",
        "Edit",
        json!({"file_path": "src/rows.rs", "old_string": "a", "new_string": "b\nc"}),
        true,
        "",
    );
    call(
        &mut thread,
        "4",
        "Bash",
        json!({"command": "cargo test"}),
        true,
        PASSED_OUTPUT,
    );

    let runs: Vec<usize> = thread
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Run { calls, .. } => Some(calls.len()),
            _ => None,
        })
        .collect();

    assert_eq!(runs, [2, 1, 1]);

    for look in [Look::Lines, Look::Bubbles] {
        let dump = dump(&thread, look).to_lowercase();

        assert!(dump.contains("explore read rows.rs · search peek"), "{dump}");
        assert!(dump.contains("change rows.rs +2 −1"), "{dump}");
        assert!(dump.contains("check ✓ cargo test: 12 tests passed"), "{dump}");
    }
}

#[test]
fn a_result_finds_its_call_in_an_earlier_run() {
    let mut thread = Thread::default();

    let tool = |id: &str, name: &str, input: serde_json::Value| {
        event_of(
            Some("ada"),
            Kind::Tool {
                id: id.into(),
                name: name.into(),
                input,
            },
        )
    };

    thread.push(&event_of(Some("ada"), Kind::TurnStart));
    thread.push(&tool("1", "Read", json!({"file_path": "x.rs"})));
    thread.push(&tool("2", "Bash", json!({"command": "ls"})));
    thread.push(&event_of(
        Some("ada"),
        Kind::ToolResult {
            id: "1".into(),
            ok: true,
            output: "text".into(),
        },
    ));

    let Some(Item::Run { calls, .. }) = thread.items.first() else {
        panic!("0 run");
    };

    assert!(calls[0].output.is_some());
}

#[test]
fn a_failed_check_shows_its_lines_until_a_later_run_passes() {
    let mut thread = Thread::default();

    thread.push(&event_of(Some("ada"), Kind::TurnStart));
    call(
        &mut thread,
        "1",
        "Bash",
        json!({"command": "cargo test"}),
        false,
        FAILED_OUTPUT,
    );

    for look in [Look::Lines, Look::Bubbles] {
        let dump = dump(&thread, look);

        assert!(dump.contains("check ✗ "), "{dump}");
        assert!(dump.contains("2 of 12 tests failed"), "{dump}");
        assert!(dump.contains("test chat::kinds ... FAILED"), "{dump}");
        assert!(dump.contains("└ 4 of 8 lines · click: all"), "{dump}");
    }

    assert!(thread.checks[0].failed);

    call(
        &mut thread,
        "2",
        "Edit",
        json!({"file_path": "x.rs", "old_string": "a", "new_string": "b"}),
        true,
        "",
    );
    call(
        &mut thread,
        "3",
        "Bash",
        json!({"command": "cargo test"}),
        true,
        PASSED_OUTPUT,
    );

    // the run of the old failure draws again: 0 failed lines now
    assert_eq!(thread.touched.get(), 0);

    for look in [Look::Lines, Look::Bubbles] {
        let dump = dump(&thread, look);

        assert!(!dump.contains("test chat::kinds ... FAILED"), "{dump}");
        assert!(dump.contains("2 of 12 tests failed"), "{dump}");
    }

    assert_eq!(thread.checks.len(), 1);
    assert!(!thread.checks[0].failed);
    assert_eq!(thread.checks[0].detail, "12 tests passed");
}

#[test]
fn a_later_run_takes_the_place_of_the_checks_it_covers() {
    let mut thread = Thread::default();

    let mut run = |id: &str, command: &str, ok: bool| {
        let output = if ok { PASSED_OUTPUT } else { FAILED_OUTPUT };

        call(&mut thread, id, "Bash", json!({"command": command}), ok, output);
    };

    run("1", "cargo test chat", false);
    run("2", "cargo test --test tidy", false);
    run("3", "pnpm build", false);

    // a narrower run: the wider one stays
    run("4", "cargo test", false);
    run("5", "cargo test chat", true);

    let commands = |thread: &Thread| -> Vec<(String, bool)> {
        thread
            .checks
            .iter()
            .map(|check| (check.command.clone(), check.failed))
            .collect()
    };

    assert_eq!(
        commands(&thread),
        [("cargo test".to_string(), true), ("pnpm build".to_string(), true)]
    );
}

#[test]
fn a_run_head_keeps_the_case_of_a_file_name() {
    let mut edit = bash("ls");

    edit.name = "Edit".into();
    edit.input = json!({"file_path": "src/retry.rs", "old_string": "a", "new_string": "b"});

    assert_eq!(run_lines(&[edit], 0.0).0, "retry.rs +1 −1");
    assert_eq!(run_lines(&[bash("ls")], 0.0).0, "Run ls");
}
