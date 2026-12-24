use super::*;

#[path = "host_sequence_tests.rs"]
mod host_sequence_tests;

#[path = "host_sequence_check_tests.rs"]
mod host_sequence_check_tests;

#[path = "host_sequence_guest_tests.rs"]
mod host_sequence_guest_tests;

#[path = "host_child_tests.rs"]
mod host_child_tests;

#[path = "host_setup_tests.rs"]
mod host_setup_tests;

#[path = "host_stream_tests.rs"]
mod host_stream_tests;

#[path = "host_compact_tests.rs"]
mod host_compact_tests;

#[path = "host_move_tests.rs"]
mod host_move_tests;

#[path = "host_sandbox_tests.rs"]
mod host_sandbox_tests;

pub(super) fn test_host(id: String, harness_tx: Sender<(String, Out)>) -> Host {
    Host {
        id,
        exe: PathBuf::new(),
        build: None,
        build_checked: Instant::now(),
        sessions: HashMap::new(),
        asks: HashMap::new(),
        gates: HashMap::new(),
        harness_tx,
        last: Instant::now(),
        stopping: false,
        subs: std::cell::RefCell::default(),
        live: HashMap::new(),
        turn_use: HashMap::new(),
        setup_running: false,
        checks_running: 0,
        queue: Vec::new(),
        later: Vec::new(),
        subagents: crate::engine::subagents::Tracker::default(),
        sub_scan: Instant::now(),
        held: Vec::new(),
        carrying: HashMap::new(),
        kid: Kid::default(),
        kids_at: Instant::now(),
        told: HashMap::new(),
        blocked: std::collections::HashSet::new(),
        repeats: HashMap::new(),
        watch: std::cell::RefCell::default(),
        inputs: None,
        claims: std::cell::RefCell::default(),
        effects: std::cell::RefCell::default(),
        resume: HashMap::new(),
        models: HashMap::new(),
    }
}

/// An agent's "done" while its checks are stale or red is logged and answered as not verified.
#[test]
fn done_with_stale_checks_is_marked_not_verified() {
    let thread = store::Thread::new("t", "task", Path::new("/tmp"), vec!["ada".into()]);

    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    crate::engine::checks::ledger_update(&thread.id, |_| ());
    let (htx, _harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);

    let done = host
        .cmd(&json!({"op": "status", "agent": "ada", "state": "done", "note": "all good"}))
        .unwrap();
    let working = host
        .cmd(&json!({"op": "status", "agent": "ada", "state": "working", "note": ""}))
        .unwrap();
    let notes: Vec<String> = store::events(&thread.id)
        .into_iter()
        .filter_map(|event| match event.kind {
            Kind::Status { note, .. } => Some(note),
            _ => None,
        })
        .collect();

    assert_eq!(done["unverified"], json!(["checks stale"]));
    assert_eq!(working["unverified"], json!([]));
    assert_eq!(notes[0], "all good · not verified: checks stale");
}

/// The same tool call 4 times in a row: 1 line for the owner; a different call starts anew.
#[test]
fn a_repeated_tool_call_is_named_once() {
    let thread = store::Thread::new("t", "task", Path::new("/tmp"), vec!["ada".into()]);

    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    let (htx, _harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);

    let call = |id: &str, command: &str| {
        Out::Event(Kind::Tool {
            id: id.into(),
            name: "Bash".into(),
            input: json!({"command": command}),
        })
    };

    for i in 0..5 {
        host.harness("ada".into(), call(&format!("t{i}"), "ls"));
    }

    host.harness("ada".into(), call("t9", "pwd"));
    let stuck = store::events(&thread.id)
        .into_iter()
        .filter(|event| matches!(&event.kind, Kind::Error { message } if message.contains("4 times in a row")))
        .count();

    assert_eq!(stuck, 1);
}

/// "done": the owner's hairline says what the agent left uncommitted.
#[test]
fn done_tells_what_is_left_in_the_worktree() {
    let dir = crate::infra::fixture::temp_dir("done-left");

    crate::infra::fixture::sh(&dir, "git init -q && touch a.rs b.rs");

    let thread = store::Thread::new("t", "task", &dir, vec!["ada".into()]);

    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    let (htx, _harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);

    host.cmd(&json!({"op": "status", "agent": "ada", "state": "done", "note": "all good."}))
        .unwrap();
    let notes: Vec<String> = store::events(&thread.id)
        .into_iter()
        .filter_map(|event| match event.kind {
            Kind::Status { note, .. } => Some(note),
            _ => None,
        })
        .collect();

    assert_eq!(notes[0], "all good, 2 files left in the worktree");
}
