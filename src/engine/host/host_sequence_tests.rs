use super::*;

#[test]
pub(crate) fn a_sequence_goes_with_the_task_moves_on_reports_and_waits_at_gates() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    crate::engine::sequences::fixtures::install();
    let thread = store::Thread::new("flow test", "task", Path::new("/tmp"), vec!["ada".into()]);

    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    let (htx, harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);
    let sequence = || store::load(&thread.id).unwrap().sequence_of("ada").unwrap();

    // set before the 1st message: the step waits for the task
    host.cmd(&json!({"op": "flow_set", "flow": "chore"})).unwrap();

    assert!(host.later.is_empty() && !sequence().sent);

    host.cmd(&json!({"op": "prompt", "text": "do it"})).unwrap();
    let (to, message) = host.later.pop().unwrap();

    assert_eq!(to, "ada");
    assert!(
        message.starts_with("[codehead sequence: chore · step 1/3: implement]") && message.ends_with("do it"),
        "{message}"
    );
    assert!(sequence().sent);

    // only the sequence's agent reports it (bob has 0 sequence); the reply holds the next step
    assert!(host.cmd(&json!({"op": "flow_step", "agent": "bob"})).is_err());

    let step_reply = host.cmd(&json!({"op": "flow_step", "agent": "ada"})).unwrap();

    assert!(step_reply["text"].as_str().unwrap().contains("step 2/3: verify"));

    // a switch after the sequence: the queued sequence starts when it ends
    host.cmd(&json!({"op": "flow_set", "flow": "new feature", "mode": "after"}))
        .unwrap();

    assert_eq!(sequence().queued.unwrap().sequence, "new-feature");

    host.cmd(&json!({"op": "flow_step", "agent": "ada"})).unwrap();
    let next_sequence = host.cmd(&json!({"op": "flow_step", "agent": "ada"})).unwrap();

    assert!(
        next_sequence["text"]
            .as_str()
            .unwrap()
            .contains("[codehead sequence: new feature · step 1/9: scrutinize-task]"),
        "{next_sequence}"
    );
    assert_eq!(sequence().sequence, "new-feature");

    // a gate: the agent waits, the owner's outcome picks the edge
    host.cmd(&json!({"op": "flow_jump", "node": 3})).unwrap();
    let (_, gate_step) = host.later.pop().unwrap();

    assert!(gate_step.contains("plan approval") && gate_step.contains("Gate:"));

    let gate_reply = host.cmd(&json!({"op": "flow_step", "agent": "ada"})).unwrap();

    assert_eq!(gate_reply["wait"], "owner");

    // the owner's view still showed the step before: 0 answer and 0 skip for the gate they did not see
    for op in ["flow_answer", "flow_skip"] {
        let stale = host.cmd(&json!({"op": op, "agent": "ada", "choice": "approved", "shown": 2}));

        assert_eq!(stale, Err("that step is over: look at the sequence again".into()));
    }

    assert!(
        host.cmd(&json!({"op": "flow_step", "agent": "ada", "pass_gate": true}))
            .is_err(),
        "ada is 0 autopilot agent of the roster"
    );

    verify_a_sequence_goes_with_the_task_moves_on_reports_and_waits_at_gates(&thread, host);

    drop(harness_rx);
    drop(env_lock);
}

/// The owner's message at a gate: the agent reads that the wait stays; after the answer: 0 note.
fn assert_a_message_at_a_gate_keeps_the_wait(thread: &store::Thread, host: &mut Host) {
    let note = super::sequence_owner::WAIT_NOTE;

    host.cmd(&json!({"op": "prompt", "text": "why 2 phases?"})).unwrap();
    let (to, message) = host.later.pop().unwrap();

    assert_eq!(to, "ada");
    assert!(
        message.starts_with(note) && message.ends_with("why 2 phases?"),
        "{message}"
    );
    assert!(
        store::load(&thread.id)
            .unwrap()
            .sequence_of("ada")
            .unwrap()
            .wait
            .is_some()
    );
}

fn verify_a_sequence_goes_with_the_task_moves_on_reports_and_waits_at_gates(thread: &store::Thread, mut host: Host) {
    assert_a_message_at_a_gate_keeps_the_wait(thread, &mut host);

    host.cmd(&json!({"op": "flow_answer", "choice": "changes", "note": "split it"}))
        .unwrap();
    let (_, revised) = host.later.pop().unwrap();

    assert!(
        revised.starts_with("[the owner] split it") && revised.contains("step 3/9: plan"),
        "{revised}"
    );

    host.cmd(&json!({"op": "prompt", "text": "1 more thing"})).unwrap();
    let (_, plain) = host.later.pop().unwrap();

    assert_eq!(plain, "1 more thing", "0 wait: 0 note");

    // peer review: the sequence's own agent asks another agent (roles are gone)
    host.cmd(&json!({"op": "flow_jump", "node": 6})).unwrap();
    let (to, review_step) = host.later.pop().unwrap();

    assert!(
        to == "ada" && review_step.contains("peer-review") && review_step.contains("`agents`"),
        "{review_step}"
    );

    let log: Vec<String> = store::events(&thread.id)
        .into_iter()
        .filter_map(|event| match event.kind {
            Kind::Sequence { text, .. } => Some(text),
            _ => None,
        })
        .collect();

    assert!(
        log.iter()
            .any(|line| line
                .starts_with("⏸ new feature · gate plan approval: waits for the owner (approve · changes)")),
        "{log:?}"
    );
    assert!(
        log.iter().any(|line| line == "▶ chore · step 1/3 implement · @ada"),
        "steps name their flow: {log:?}"
    );

    let _ = std::fs::remove_dir_all(store::thread_dir(&thread.id));
}

/// 2 agents, 2 sequences: each `sequence_step` moves only its own; owner ops name the agent once 2+ run.
#[test]
pub(crate) fn each_agent_runs_its_own_sequence() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    crate::engine::sequences::fixtures::install();
    let thread = store::Thread::new("2 flows", "task", Path::new("/tmp"), vec!["ada".into(), "zed".into()]);

    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    let (htx, harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);
    let sequence = |agent: &str| store::load(&thread.id).unwrap().sequence_of(agent);

    host.cmd(&json!({"op": "flow_set", "flow": "chore", "agent": "ada"}))
        .unwrap();
    host.cmd(&json!({"op": "flow_set", "flow": "new feature", "agent": "zed"}))
        .unwrap();

    assert!(
        host.cmd(&json!({"op": "flow_set", "flow": "chore", "agent": "bob"}))
            .is_err(),
        "bob is not on the thread"
    );

    // the task goes to the lead; each agent gets its step 1 with the task under it
    host.cmd(&json!({"op": "prompt", "text": "do it"})).unwrap();
    let ada = host
        .later
        .iter()
        .find(|(agent, _)| agent == "ada")
        .map(|(_, message)| message.clone())
        .unwrap();
    let zed = host
        .later
        .iter()
        .find(|(agent, _)| agent == "zed")
        .map(|(_, message)| message.clone())
        .unwrap();

    assert!(
        ada.starts_with("[codehead sequence: chore · step 1/3: implement]") && ada.ends_with("do it"),
        "{ada}"
    );
    assert!(
        zed.starts_with("[codehead sequence: new feature · step 1/9: scrutinize-task]") && zed.ends_with("do it"),
        "{zed}"
    );
    assert_eq!(host.later.len(), 2);

    // zed reports its step: only its sequence moves
    let result = host.cmd(&json!({"op": "flow_step", "agent": "zed"})).unwrap();

    assert!(
        result["text"].as_str().unwrap().contains("step 2/9: open-questions"),
        "{result}"
    );
    assert_eq!((sequence("ada").unwrap().node, sequence("zed").unwrap().node), (0, 1));

    // owner ops: 2 sequences → the agent is named
    let error = host.cmd(&json!({"op": "flow_skip"})).unwrap_err();

    assert!(error.contains("@ada") && error.contains("@zed"), "{error}");

    host.cmd(&json!({"op": "flow_skip", "agent": "ada"})).unwrap();

    assert_eq!(sequence("ada").unwrap().node, 1);

    // the sequence lines are the agent's events
    verify_each_agent_runs_its_own_sequence(&thread, host, sequence);

    drop(harness_rx);
    drop(env_lock);
}

fn verify_each_agent_runs_its_own_sequence(
    thread: &store::Thread,
    mut host: Host,
    sequence: impl Fn(&str) -> Option<crate::engine::sequences::run::SequenceState>,
) {
    let sequences: Vec<(Option<String>, String)> = store::events(&thread.id)
        .into_iter()
        .filter_map(|event| match event.kind {
            Kind::Sequence { text, .. } => Some((event.agent, text)),
            _ => None,
        })
        .collect();

    assert!(
        sequences
            .iter()
            .any(|(agent, line)| agent.as_deref() == Some("zed") && line.starts_with("▶ new feature · step 1/9")),
        "{sequences:?}"
    );

    // zed's sequence goes, ada's stays
    host.cmd(&json!({"op": "flow_clear", "agent": "zed"})).unwrap();

    assert!(sequence("zed").is_none() && sequence("ada").is_some());

    // bob replaces ada: ada's sequence goes to bob, its step again with bob's 1st message
    host.later.clear();

    // an agent that cannot join: ada and its sequence stay
    assert!(
        host.cmd(&json!({"op": "leave", "agent": "ada", "to": "ghost"}))
            .is_err()
    );
    assert!(sequence("ada").is_some());

    host.cmd(&json!({"op": "leave", "agent": "ada", "to": "bob"})).unwrap();

    assert!(sequence("ada").is_none() && sequence("bob").is_some_and(|state| !state.sent && state.node == 1));

    host.cmd(&json!({"op": "prompt", "to": ["bob"], "text": "take over"}))
        .unwrap();
    let bob = host
        .later
        .iter()
        .find(|(agent, _)| agent == "bob")
        .map(|(_, message)| message.clone())
        .unwrap();

    assert!(
        bob.starts_with("[codehead sequence: chore · step 2/3") && bob.ends_with("take over"),
        "{bob}"
    );

    // zed leaves (0 replacement): 0 sequence left
    host.cmd(&json!({"op": "leave", "agent": "zed"})).unwrap();

    assert!(sequence("zed").is_none());

    let _ = std::fs::remove_dir_all(store::thread_dir(&thread.id));
}

/// A rename keeps the sequence with its agent, also the 1 sequence of an older thread's lead; 0 copy stays.
#[test]
pub(crate) fn a_renamed_agent_keeps_its_sequence() {
    let mut thread = store::Thread::new("rename", "task", Path::new("/tmp"), vec!["ada".into(), "zed".into()]);

    thread.sequence = Some(crate::engine::sequences::run::SequenceState {
        sequence: "chore".into(),
        ..Default::default()
    });
    thread.set_sequence(
        "zed",
        Some(crate::engine::sequences::run::SequenceState {
            sequence: "code-review".into(),
            ..Default::default()
        }),
    );
    thread.rename_agent("ada", "nova");

    assert_eq!(thread.agents, ["nova", "zed"]);
    assert_eq!(
        thread.sequence_map().keys().cloned().collect::<Vec<_>>(),
        ["nova", "zed"]
    );
    assert_eq!(
        thread.sequence_of("nova").map(|state| state.sequence),
        Some("chore".into())
    );

    thread.rename_agent("zed", "rex");

    assert_eq!(
        thread.sequence_of("rex").map(|state| state.sequence),
        Some("code-review".into())
    );
    assert!(thread.sequence_of("zed").is_none() && thread.sequence_of("ada").is_none());
}

/// An older version's thread: its 1 sequence is the lead's; a save keeps `flow` = the lead's.
#[test]
pub(crate) fn an_old_thread_sequence_belongs_to_the_lead() {
    let mut thread = store::Thread::new("old", "task", Path::new("/tmp"), vec!["ada".into(), "zed".into()]);

    thread.sequence = Some(crate::engine::sequences::run::SequenceState {
        sequence: "chore".into(),
        node: 2,
        ..Default::default()
    });

    assert_eq!(thread.sequence_of("ada").map(|state| state.node), Some(2));
    assert!(thread.sequence_of("zed").is_none());

    thread.set_sequence(
        "zed",
        Some(crate::engine::sequences::run::SequenceState {
            sequence: "code-review".into(),
            ..Default::default()
        }),
    );

    assert_eq!(
        (
            thread.sequences.len(),
            thread.sequence.as_ref().map(|state| state.sequence.as_str())
        ),
        (2, Some("chore"))
    );

    thread.set_sequence("ada", None);

    assert!(thread.sequence.is_none() && thread.sequence_of("ada").is_none() && thread.sequence_of("zed").is_some());
}

/// A sequence that ships unchecked says so in the log once, when it is set: 0 repeat per step.
#[test]
pub(crate) fn setting_a_sequence_logs_its_lint_once() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = crate::engine::sequences::user_dir(crate::engine::sequences::SEQUENCES);

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("unchecked.toml"),
        "name = \"unchecked\"\n\n[[step]]\nuse = \"implement\"\n\n[[step]]\ndo = \"draft-pr\"\n",
    )
    .unwrap();
    let thread = store::Thread::new("lint test", "task", Path::new("/tmp"), vec!["ada".into()]);

    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    let (htx, _harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);

    host.cmd(&json!({"op": "flow_set", "flow": "unchecked"})).unwrap();
    host.cmd(&json!({"op": "prompt", "text": "do it"})).unwrap();
    let lint: Vec<String> = store::events(&thread.id)
        .into_iter()
        .filter_map(|event| match event.kind {
            Kind::Sequence { text, .. } if text.starts_with('⚠') => Some(text),
            _ => None,
        })
        .collect();

    assert_eq!(lint.len(), 1, "{lint:?}");
    assert!(lint[0].contains("0 check above it"), "{lint:?}");

    let _ = std::fs::remove_file(dir.join("unchecked.toml"));
    let _ = std::fs::remove_dir_all(store::thread_dir(&thread.id));

    drop(env_lock);
}
