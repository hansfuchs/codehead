use super::*;

/// A justfile with a `check` recipe gives `just check`; 0 recipe, 0 justfile: 0 check.
#[test]
fn the_check_is_the_justfile_check_recipe() {
    let dir = std::env::temp_dir().join(format!("codehead-ship-{}", crate::engine::new_id()));

    std::fs::create_dir_all(&dir).unwrap();

    assert_eq!(check_command(&dir), None);

    std::fs::write(dir.join("justfile"), "build:\n    cargo build\n").unwrap();

    assert_eq!(check_command(&dir), None);

    std::fs::write(dir.join("justfile"), "# all\ncheck: fmt\n    cargo test\n").unwrap();

    assert_eq!(check_command(&dir), Some(vec!["just".into(), "check".into()]));
}

/// The digest keeps error lines with their next line and the tail; 0 passing noise.
#[test]
fn the_digest_keeps_failures_and_the_tail() {
    let mut output = String::new();

    for i in 0..100 {
        let _ = writeln!(output, "   Compiling crate{i}");
    }

    output.push_str("error[E0308]: mismatched types\n  --> src/a.rs:3:5\n");

    for i in 0..30 {
        let _ = writeln!(output, "noise {i}");
    }

    output.push_str("test result: FAILED. 1 failed\n");

    let digest = digest(&output);

    assert!(digest.contains("error[E0308]") && digest.contains("src/a.rs:3:5"));
    assert!(digest.contains("test result: FAILED"));
    assert!(!digest.contains("Compiling crate5\n"));
}

/// Passed tests named after failures leave the room to the failed one.
#[test]
fn the_digest_names_the_failed_test_not_the_passed_ones() {
    let mut output = String::new();

    for i in 0..200 {
        let _ = writeln!(output, "test checks::a_failed_hook_stops_the_commit_{i} ... ok");
    }

    output.push_str("test code::the_key_arrives ... FAILED\n");

    for i in 0..40 {
        let _ = writeln!(output, "noise {i}");
    }

    let digest = digest(&output);

    assert!(digest.contains("the_key_arrives ... FAILED"));
    assert!(!digest.contains("a_failed_hook"));
}

/// The why: the owner's messages and the agents' `change:` lines since the last commit.
#[test]
fn the_intent_holds_owner_requests_and_change_lines() {
    let _env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let thread = store::Thread::new("ship", "task", Path::new("/tmp"), vec!["ada".into()]);

    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();

    let events = [
        (
            None,
            Kind::Prompt {
                from: "owner".into(),
                to: vec!["ada".into()],
                text: "make the box round".into(),
            },
        ),
        (
            Some("ada"),
            Kind::Text {
                text: "Done.\nchange: rounded corners join the prompt box".into(),
            },
        ),
        (
            Some("ada"),
            Kind::Text {
                text: "a note without a change line".into(),
            },
        ),
    ];

    for (agent, kind) in events {
        store::append(&thread.id, &store::Event::new(agent, kind)).unwrap();
    }

    let why = intent(&thread.id, 0);

    assert_eq!(
        why,
        "- owner: make the box round\n- change: rounded corners join the prompt box\n"
    );
}

/// The staged lines outside tests: a test file's lines count for 0.
#[test]
fn staged_lines_leave_out_test_files() {
    let dir = crate::infra::fixture::temp_dir("ship-lines");

    crate::infra::fixture::sh(
        &dir,
        "git init -q && mkdir -p src tests && printf 'a\\nb\\n' > src/lib.rs && printf 'x\\n' > src/lib_tests.rs \
         && printf 'y\\n' > tests/it.rs && git add -A",
    );

    let lines = staged_lines(&dir);

    assert_eq!(lines, Lines { added: 2, removed: 0 });

    let _ = std::fs::remove_dir_all(&dir);
}

/// A pass stamps the tree: a 2nd ship skips the check, a changed file runs it again, a failure stamps 0.
#[test]
fn the_check_runs_once_per_tree() {
    let _env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = crate::infra::fixture::temp_dir("ship-once");
    let id = format!("ship-once-{}", crate::engine::new_id());
    let command = vec!["just".to_string(), "check".to_string()];
    let runs = std::cell::Cell::new(0);

    let pass = || {
        runs.set(runs.get() + 1);
        Ok((true, String::new()))
    };

    // own content per run: a tree id names content, a stamp of an earlier run would match
    crate::infra::fixture::sh(&dir, "git init -q");
    std::fs::write(dir.join("lib.rs"), &id).unwrap();

    assert_eq!(check_once(&dir, &id, &command, pass), Ok(None));
    assert_eq!(check_once(&dir, &id, &command, pass), Ok(None));
    assert_eq!(runs.get(), 1);

    std::fs::write(dir.join("lib.rs"), format!("{id} 2")).unwrap();
    let failed = check_once(&dir, &id, &command, || Ok((false, "error: x".into())));

    assert!(matches!(failed, Ok(Some(Prepared::Failed { .. }))));
    assert_eq!(check_once(&dir, &id, &command, pass), Ok(None));
    assert_eq!(runs.get(), 2);

    std::fs::write(dir.join("lib.rs"), format!("{id} 3")).unwrap();
    let tree = crate::engine::edits::tree(&dir).unwrap();

    crate::engine::checks::record_passed(&tree, "checks.toml");

    assert_eq!(check_once(&dir, &id, &command, pass), Ok(None));
    assert_eq!(runs.get(), 2);

    let _ = std::fs::remove_dir_all(&dir);
}

/// More warnings than fit: the result at the end stays.
#[test]
fn a_long_digest_keeps_its_1st_failure_and_its_tail() {
    let warnings = (0..400).fold(String::from("error: the 1st\n"), |mut text, i| {
        let _ = writeln!(text, "warning: unused variable {i}");

        text
    });

    let digest = digest(&format!("{warnings}test result: FAILED. 1 failed\n"));

    assert!(digest.starts_with("error: the 1st"));
    assert!(digest.ends_with("test result: FAILED. 1 failed"), "{digest}");
    assert!(digest.chars().count() <= DIGEST_MAX);
}
