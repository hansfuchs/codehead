use super::*;

/// A repo NAME with sequence `guested` (STEPS: its toml after the name) and lint `test -f ok`.
fn guested_repo(name: &str, steps: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-sequence-guest-{name}-{}", std::process::id()));
    let sequences = dir.join(".codehead/sequences");

    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::create_dir_all(&sequences).unwrap();
    std::fs::write(sequences.join("guested.toml"), format!("name = \"guested\"\n{steps}")).unwrap();
    std::fs::write(dir.join(".codehead/checks.toml"), "[checks]\nlint = \"test -f ok\"\n").unwrap();

    dir
}

const REVIEWED: &str = "[[step]]\ntext = \"build it\"\n[[step]]\nid = \"review\"\nlabel = \"review\"\ntext = \"review it\"\nagent = \"@bob\"\n[[step]]\nlabel = \"ship\"\ntext = \"ship it\"\n";

/// Roster agent bob; sequence `guested` for ada on a thread with AGENTS in DIR, its task sent.
fn started(dir: &Path, agents: &[&str]) -> (store::Thread, Host, mpsc::Receiver<Input>) {
    // bob only: a roster ada (autopilot by default) would pass gates in other tests
    let blank: crate::engine::roster::Agent = toml::from_str("").unwrap();

    crate::engine::roster::save(&crate::engine::roster::Agent {
        name: "bob".into(),
        ..blank
    })
    .unwrap();

    let names = agents.iter().map(|name| (*name).to_string()).collect();
    let thread = store::Thread::new("guest test", "make the parser fast", dir, names);

    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();

    let (harness_tx, _) = mpsc::channel();
    let (inputs, received) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), harness_tx);

    host.inputs = Some(inputs);
    host.cmd(&json!({"op": "flow_set", "agent": "ada", "flow": "guested"}))
        .unwrap();
    host.cmd(&json!({"op": "prompt", "text": "do it"})).unwrap();
    host.later.clear();

    (thread, host, received)
}

fn node(thread: &store::Thread, agent: &str) -> usize {
    store::load(&thread.id).unwrap().sequence_of(agent).unwrap().node
}

fn sequence_lines(thread: &store::Thread) -> String {
    store::events_tail(&thread.id, 1 << 20)
        .iter()
        .filter_map(|event| match &event.kind {
            Kind::Sequence { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_guest_step_goes_to_its_agent_and_its_report_hands_back_to_the_owner() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = guested_repo("hands", REVIEWED);
    let (thread, mut host, _) = started(&dir, &["ada"]);

    let handed = host.cmd(&json!({"op": "flow_step", "agent": "ada"})).unwrap();
    let (to, review) = host.later.pop().unwrap();

    assert_eq!((handed["handed"].as_str(), to.as_str()), (Some("bob"), "bob"));
    assert!(
        review.starts_with("[you run step review of @ada's sequence · task: guest test")
            && review.contains("`of`: ada, `step`: review")
            && review.contains("step 2/3: review")
            && !review.contains(crate::engine::sequences::OUTLINE_HEAD),
        "{review}"
    );

    let refused = host.cmd(&json!({"op": "flow_step", "agent": "ada"})).unwrap_err();

    assert_eq!(refused, "@bob runs this step: wait for its report");

    let stale = host.cmd(&json!({"op": "flow_step", "agent": "bob", "of": "ada", "step": "build"}));

    assert_eq!(
        stale.unwrap_err(),
        "your guest step of @ada's sequence is done: 0 step to report"
    );

    let back = host
        .cmd(&json!({"op": "flow_step", "agent": "bob", "of": "@ada", "step": "review"}))
        .unwrap();
    let (to, ship) = host.later.pop().unwrap();

    assert_eq!((back["handed"].as_str(), to.as_str()), (Some("ada"), "ada"));
    assert!(
        ship.starts_with("[codehead sequence: guested · step 3/3: ship]"),
        "{ship}"
    );
    assert_eq!(node(&thread, "ada"), 2);

    let again = host.cmd(&json!({"op": "flow_step", "agent": "bob", "of": "ada", "step": "review"}));

    assert_eq!(
        again.unwrap_err(),
        "your guest step of @ada's sequence is done: 0 step to report"
    );

    let _ = std::fs::remove_dir_all(&dir);

    drop(env_lock);
}

#[test]
fn a_guest_with_its_own_sequence_reports_each_run_apart() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = guested_repo("apart", REVIEWED);
    let (thread, mut host, _) = started(&dir, &["ada", "bob"]);

    host.cmd(&json!({"op": "flow_set", "agent": "bob", "flow": "guested"}))
        .unwrap();
    host.cmd(&json!({"op": "flow_step", "agent": "ada"})).unwrap();
    host.later.clear();

    // bob's own step 1, then ada's guest step: each report moves its own run
    host.cmd(&json!({"op": "flow_step", "agent": "bob"})).unwrap();

    assert_eq!((node(&thread, "ada"), node(&thread, "bob")), (1, 1));

    host.cmd(&json!({"op": "flow_step", "agent": "bob", "of": "ada", "step": "review"}))
        .unwrap();

    assert_eq!((node(&thread, "ada"), node(&thread, "bob")), (2, 1));

    let _ = std::fs::remove_dir_all(&dir);

    drop(env_lock);
}

#[test]
fn a_guest_not_in_the_roster_leaves_the_step_to_the_owner() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = guested_repo("missing", &REVIEWED.replace("@bob", "DNA"));
    let (thread, mut host, _) = started(&dir, &["ada"]);

    let reply = host.cmd(&json!({"op": "flow_step", "agent": "ada"})).unwrap();

    assert!(
        reply["text"]
            .as_str()
            .unwrap()
            .starts_with("[codehead sequence: guested · step 2/3: review]"),
        "{reply}"
    );
    assert!(
        sequence_lines(&thread).contains("@DNA: 0 such agent in the roster · step review runs on @ada"),
        "{}",
        sequence_lines(&thread)
    );

    let _ = std::fs::remove_dir_all(&dir);

    drop(env_lock);
}

#[test]
fn a_guest_verdict_fail_sends_its_findings_to_the_owner() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let steps = "[[step]]\nid = \"build\"\ntext = \"build it\"\n[[step]]\nid = \"review\"\ntext = \"review it\"\nagent = \"bob\"\noutput = \"verdict\"\n[[step]]\nwhen = { review = \"pass\" }\nelse = { to = \"build\", max = 2 }\n[[step]]\ntext = \"ship it\"\n";
    let dir = guested_repo("verdict", steps);
    let (thread, mut host, _) = started(&dir, &["ada"]);
    let findings = json!([{"file": "src/parse.rs", "line": 3, "blocking": true, "text": "leaks the buffer"}]);

    host.cmd(&json!({"op": "flow_step", "agent": "ada"})).unwrap();
    host.later.clear();
    host.cmd(&json!({"op": "flow_step", "agent": "bob", "of": "ada", "step": "review", "verdict": "fail", "findings": findings}))
        .unwrap();

    let (to, round) = host.later.pop().unwrap();

    assert_eq!((to.as_str(), node(&thread, "ada")), ("ada", 0));
    assert!(
        round.contains("round 1/2") && round.contains("src/parse.rs:3"),
        "{round}"
    );
    assert!(round.contains("leaks the buffer"), "{round}");

    let _ = std::fs::remove_dir_all(&dir);

    drop(env_lock);
}

#[test]
fn a_failed_check_below_a_guest_step_goes_back_to_the_owner() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let steps = REVIEWED.replace(
        "[[step]]\nlabel = \"ship\"",
        "[[step]]\nrun = \"lint\"\n[[step]]\nlabel = \"ship\"",
    );
    let dir = guested_repo("check", &steps);
    let (thread, mut host, received) = started(&dir, &["ada"]);

    host.cmd(&json!({"op": "flow_step", "agent": "ada"})).unwrap();
    host.later.clear();

    let reply = host
        .cmd(&json!({"op": "flow_step", "agent": "bob", "of": "ada", "step": "review"}))
        .unwrap();

    assert!(reply["checking"].is_string(), "{reply}");

    let Ok(Input::Check(done)) = received.recv_timeout(Duration::from_secs(20)) else {
        panic!("0 check result");
    };

    host.sequence_check_done(done);

    let (to, failure) = host.later.pop().unwrap();

    assert_eq!((to.as_str(), node(&thread, "ada")), ("ada", 0));
    assert!(failure.starts_with("[codehead check] `test -f ok` failed"), "{failure}");

    let _ = std::fs::remove_dir_all(&dir);

    drop(env_lock);
}
