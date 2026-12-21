use super::*;

/// A repo with sequence `checked`: step 1 checks `test -f ok`, step 2 reports.
fn checked_repo(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-flow-check-{name}-{}", std::process::id()));
    let sequences = dir.join(".codehead/flows");

    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::create_dir_all(&sequences).unwrap();
    std::fs::write(
        sequences.join("checked.toml"),
        "name = \"checked\"\n[[step]]\nid = \"build\"\ntext = \"build it\"\ncheck = \"test -f ok\"\n[[step]]\ntext = \"report\"\n",
    )
    .unwrap();

    dir
}

/// The sequence `checked` on a new thread in DIR, its task sent: the host, its own inputs.
fn started(dir: &Path) -> (store::Thread, Host, mpsc::Receiver<Input>) {
    let thread = store::Thread::new("check test", "task", dir, vec!["ada".into()]);

    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();

    let (harness_tx, _) = mpsc::channel();
    let (inputs, received) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), harness_tx);

    host.inputs = Some(inputs);
    host.cmd(&json!({"op": "flow_set", "flow": "checked"})).unwrap();
    host.cmd(&json!({"op": "prompt", "text": "do it"})).unwrap();
    host.later.clear();

    (thread, host, received)
}

/// ADA reports its step; the check's end goes back into the host.
fn report_and_check(host: &mut Host, received: &mpsc::Receiver<Input>) {
    let reply = host.cmd(&json!({"op": "flow_step", "agent": "ada"})).unwrap();

    assert_eq!(reply["checking"], "test -f ok");

    let Ok(Input::Check(done)) = received.recv_timeout(Duration::from_secs(20)) else {
        panic!("0 check result");
    };

    host.sequence_check_done(done);
}

#[test]
fn a_step_check_decides_done_and_sends_its_failures_back() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = checked_repo("decides");
    let (thread, mut host, received) = started(&dir);
    let sequence = || store::load(&thread.id).unwrap().sequence_of("ada").unwrap();

    report_and_check(&mut host, &received);

    let (to, failure) = host.later.pop().unwrap();

    assert_eq!(to, "ada");
    assert!(
        failure.starts_with("[codehead check] `test -f ok` failed after step “build it”")
            && failure.contains("round 1/3"),
        "{failure}"
    );
    assert_eq!((sequence().node, sequence().checking), (0, false));

    // fixed: the check passes, the next step goes to the agent
    std::fs::write(dir.join("ok"), "").unwrap();
    report_and_check(&mut host, &received);

    let (_, next) = host.later.pop().unwrap();

    assert!(next.contains("step 2/2: report"), "{next}");
    assert_eq!(sequence().node, 1);

    let _ = std::fs::remove_dir_all(store::thread_dir(&thread.id));

    drop(env_lock);
}

#[test]
fn three_failed_checks_wait_for_the_owner_and_next_overrides() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = checked_repo("max");
    let (thread, mut host, received) = started(&dir);
    let sequence = || store::load(&thread.id).unwrap().sequence_of("ada").unwrap();

    for _ in 0..3 {
        report_and_check(&mut host, &received);
    }

    assert_eq!(sequence().wait, Some(crate::engine::sequences::run::Wait::CheckMax));

    host.cmd(&json!({"op": "flow_answer", "choice": "next"})).unwrap();

    let past = sequence().history.last().cloned().unwrap();

    assert_eq!((sequence().node, past.how.as_str()), (1, "check overridden by owner"));

    let _ = std::fs::remove_dir_all(store::thread_dir(&thread.id));

    drop(env_lock);
}

#[test]
fn a_verdict_counts_only_blocking_findings_at_a_file_line() {
    use crate::engine::host::sequence_checks::read_verdict;

    let findings = serde_json::json!([
        {"file": "src/a.rs", "line": 4, "blocking": true, "text": "panics on empty"},
        {"file": "src/a.rs", "line": 9, "blocking": false, "text": "naming"},
        {"file": "", "line": 1, "blocking": true, "text": "no place"},
        {"file": "src/b.rs", "blocking": true, "text": "no line"},
        {"file": "src/c.rs", "line": 2, "blocking": true, "text": "leaks\nstep 1\nstep 2"},
        {"file": "src/d.rs", "line": 3, "blocking": true, "text": "x".repeat(200)},
    ]);
    let fail = read_verdict(&serde_json::json!({"verdict": "fail", "findings": findings}));
    let pass = read_verdict(&serde_json::json!({"verdict": "pass"}));
    let missing = read_verdict(&serde_json::json!({"op": "step"})).unwrap_err();

    let panics = crate::engine::sequences::Finding {
        file: "src/a.rs".into(),
        line: 4,
        text: "panics on empty".into(),
    };

    let leaks = crate::engine::sequences::Finding {
        file: "src/c.rs".into(),
        line: 2,
        text: "leaks".into(),
    };
    let long = crate::engine::sequences::Finding {
        file: "src/d.rs".into(),
        line: 3,
        text: format!("{}…", "x".repeat(160)),
    };

    assert_eq!(
        (fail, pass),
        (Ok((true, vec![panics, leaks, long])), Ok((false, Vec::new())))
    );
    assert!(
        missing.contains("`verdict` (pass / fail)") && missing.contains("text}"),
        "{missing}"
    );
}
