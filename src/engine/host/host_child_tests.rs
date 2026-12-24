use super::*;

/// A sub-thread deleted without its end, or with its host down 20 s after its start, ends as failed; 0 view needed.
#[test]
pub(crate) fn the_host_ends_gone_and_lost_sub_threads() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut lost = store::Thread::new("lost one", "x", Path::new("/tmp"), vec!["ada".into()]);

    let mut thread = store::Thread::new("main", "task", Path::new("/tmp"), vec!["ada".into()]);

    lost.created = crate::engine::now_ms() - 60_000;
    lost.of = Some(thread.id.clone());
    std::fs::create_dir_all(store::thread_dir(&lost.id)).unwrap();
    lost.save().unwrap();
    let mut young = store::Thread::new("young one", "x", Path::new("/tmp"), vec!["ada".into()]);

    young.of = Some(thread.id.clone());
    std::fs::create_dir_all(store::thread_dir(&young.id)).unwrap();
    young.save().unwrap();

    // an old thread of another parent named as a kid (a forged `sub_start`): never deleted
    let mut foreign = store::Thread::new("foreign", "x", Path::new("/tmp"), vec!["ada".into()]);

    foreign.created = crate::engine::now_ms() - 60_000;
    std::fs::create_dir_all(store::thread_dir(&foreign.id)).unwrap();
    foreign.save().unwrap();

    thread.kids = vec!["gone-kid".into(), lost.id.clone(), young.id.clone(), foreign.id.clone()];
    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    let (htx, harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);

    assert!(host.family_waits());

    // 5 s between looks
    host.kids_check();

    assert_eq!(store::load(&thread.id).unwrap().kids.len(), 4);

    host.kids_at = Instant::now().checked_sub(Duration::from_secs(6)).unwrap();
    host.kids_check();

    // the young one (host not up yet) runs on; the foreign one stays a kid, its thread stays
    assert_eq!(
        store::load(&thread.id).unwrap().kids,
        [young.id.clone(), foreign.id.clone()]
    );
    assert!(store::load(&lost.id).is_none(), "the lost one's thread goes");
    assert!(store::load(&foreign.id).is_some(), "a thread of another parent stays");

    let ends: Vec<(String, String)> = store::events(&thread.id)
        .into_iter()
        .filter_map(|event| match event.kind {
            Kind::SubThread { state, text, .. } => Some((state, text)),
            _ => None,
        })
        .collect();

    assert_eq!(ends.len(), 2, "{ends:?}");
    assert!(
        ends.iter().all(|(state, _)| state == "failed") && ends[1].1.contains("host ended"),
        "{ends:?}"
    );

    for id in [&thread.id, &young.id] {
        let _ = std::fs::remove_dir_all(store::thread_dir(id));
    }

    drop(harness_rx);
    drop(env_lock);
}

/// A running sub-thread holds the thread's messages (same checkout); its end logs its result and lets them go.
#[test]
pub(crate) fn a_sub_thread_holds_messages_until_it_reports_its_end() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let thread = store::Thread::new("main", "task", Path::new("/tmp"), vec!["ada".into()]);

    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    let (htx, harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);
    let mut kid = store::Thread::new("kid", "commit it", Path::new("/tmp"), vec!["ada".into()]);

    kid.id = "kid1".into();
    kid.of = Some(thread.id.clone());
    std::fs::create_dir_all(store::thread_dir(&kid.id)).unwrap();
    kid.save().unwrap();

    // a thread of another parent: refused (a lost kid gets deleted)
    let other = host.cmd(&json!({"op": "sub_start", "id": thread.id, "title": "x"}));

    host.cmd(&json!({"op": "sub_start", "id": "kid1", "title": "commit it", "text": "@ada · commit it"}))
        .unwrap();

    assert!(other.is_err());
    assert_eq!(store::load(&thread.id).unwrap().kids, ["kid1"]);

    // 0 harness spawned: the message waits
    host.deliver("ada", "next task").unwrap();
    host.deliver("ada", "and more").unwrap();

    assert_eq!(host.held.len(), 2);

    // an unknown end: 0 log, still held
    host.cmd(&json!({"op": "sub_done", "id": "other", "state": "done", "text": "x"}))
        .unwrap();

    assert_eq!(host.held.len(), 2);

    host.cmd(&json!({"op": "sub_done", "id": "kid1", "title": "commit it", "agent": "ada", "state": "done", "text": "3 commits"})).unwrap();

    // its end: a message of its agent
    assert_eq!(
        store::events(&thread.id)
            .last()
            .and_then(|event| event.agent.clone())
            .as_deref(),
        Some("ada")
    );
    assert!(store::load(&thread.id).unwrap().kids.is_empty() && host.held.is_empty());
    assert_eq!(
        host.later,
        [
            ("ada".to_string(), "next task".to_string()),
            ("ada".to_string(), "and more".to_string())
        ]
    );

    let subs: Vec<(String, String)> = store::events(&thread.id)
        .into_iter()
        .filter_map(|event| match event.kind {
            Kind::SubThread { state, text, .. } => Some((state, text)),
            _ => None,
        })
        .collect();

    assert_eq!(
        subs.iter().map(|sub| sub.0.as_str()).collect::<Vec<_>>(),
        ["running", "held", "done"],
        "1 held line, not 1 per message: {subs:?}"
    );
    assert_eq!(subs[2].1, "3 commits");

    let _ = std::fs::remove_dir_all(store::thread_dir(&thread.id));

    drop(harness_rx);
    drop(env_lock);
}

#[test]
pub(crate) fn subagents_go_into_the_log_and_end_lost_with_their_process() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let thread = store::Thread::new("subs", "task", Path::new("/tmp"), vec!["ada".into()]);

    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    let (htx, harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);

    host.harness(
        "ada".into(),
        Out::Event(Kind::Tool {
            id: "t1".into(),
            name: "Agent".into(),
            input: json!({"description": "scan", "run_in_background": true, "prompt": "scan it"}),
        }),
    );
    host.harness(
        "ada".into(),
        Out::Event(Kind::ToolResult {
            id: "t1".into(),
            ok: true,
            output: "Async agent launched\nagentId: a1".into(),
        }),
    );

    // the master's turn ended: the subagent keeps the host alive, the master counts as busy
    assert!(host.subagents.any());

    let ping = host.cmd(&json!({"op": "ping"})).unwrap();

    assert!(ping["busy"].as_array().unwrap().is_empty(), "0 session: 0 busy entry");

    host.harness(
        "ada".into(),
        Out::Exit {
            pid: 0,
            err: String::new(),
        },
    );
    let kinds: Vec<Kind> = store::events(&thread.id).into_iter().map(|event| event.kind).collect();

    assert!(
        matches!(&kinds[1], Kind::SubStart { id, background: true, prompt, .. } if id == "t1" && prompt == "scan it"),
        "{kinds:?}"
    );
    assert!(
        kinds
            .iter()
            .any(|kind| matches!(kind, Kind::SubInfo { task, .. } if task == "a1")),
        "{kinds:?}"
    );
    assert!(
        matches!(kinds.last(), Some(Kind::SubEnd { state, .. }) if state == "lost"),
        "{kinds:?}"
    );
    assert!(!host.subagents.any());

    let _ = std::fs::remove_dir_all(store::thread_dir(&thread.id));

    drop(harness_rx);
    drop(env_lock);
}

/// The old reader's end comes after the new session started and must leave the new one alive.
#[test]
fn the_end_of_a_replaced_session_leaves_the_new_one() {
    use std::os::unix::process::CommandExt;

    let (htx, _harness_rx) = mpsc::channel();
    let mut host = test_host("replaced-session".into(), htx);
    let child = std::process::Command::new("sleep")
        .arg("30")
        .stdin(std::process::Stdio::piped())
        .process_group(0)
        .spawn()
        .unwrap();
    let pid = child.id();

    host.sessions.insert(
        "ada".into(),
        Live {
            session: crate::engine::harness::Session::on(child),
            busy: false,
            interrupted: false,
            mcp: String::new(),
            access: String::new(),
            login: String::new(),
            signed: 0,
            exited: None,
            behind: super::compact::Behind::default(),
        },
    );

    host.harness(
        "ada".into(),
        Out::Exit {
            pid: pid + 1,
            err: String::new(),
        },
    );

    assert!(host.sessions.contains_key("ada"), "the new session stays");

    if let Some(live) = host.sessions.get_mut("ada") {
        live.session.kill();
    }

    host.harness(
        "ada".into(),
        Out::Exit {
            pid,
            err: String::new(),
        },
    );

    assert!(!host.sessions.contains_key("ada"), "its own end removes it");
}

/// A process the harness left holds its stdout: 0 reader end comes, the host ends the busy turn after a grace.
#[test]
fn a_harness_gone_with_its_stdout_held_ends_its_turn() {
    let thread = store::Thread::new("t", "task", Path::new("/tmp"), vec!["ada".into(), "bob".into()]);

    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    let (htx, _harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);

    let failed = |exited: Option<Instant>| {
        let mut child = std::process::Command::new("sh")
            .args(["-c", "exit 1"])
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();

        while child.try_wait().unwrap().is_none() {
            std::thread::sleep(Duration::from_millis(10));
        }

        Live {
            session: crate::engine::harness::Session::on(child),
            busy: true,
            interrupted: false,
            mcp: String::new(),
            access: String::new(),
            login: String::new(),
            signed: 0,
            exited,
            behind: super::compact::Behind::default(),
        }
    };

    host.sessions
        .insert("ada".into(), failed(Instant::now().checked_sub(Duration::from_secs(3))));
    host.sessions.insert("bob".into(), failed(None));

    host.reap_exited();
    let errors: Vec<String> = store::events(&thread.id)
        .into_iter()
        .filter_map(|event| match event.kind {
            Kind::Error { message } => Some(format!("{}: {message}", event.agent.unwrap_or_default())),
            _ => None,
        })
        .collect();

    assert!(!host.sessions.contains_key("ada"), "the gone harness's session ends");
    assert_eq!(errors, ["ada: session ended (exit Some(1))"]);
    assert!(
        host.sessions.get("bob").is_some_and(|live| live.exited.is_some()),
        "a harness just seen gone waits for its reader"
    );
}

/// A sub-thread stays until its parent has its result: its host does not end as idle before.
#[test]
fn a_sub_thread_with_work_done_keeps_its_host_until_it_reports() {
    let mut thread = store::Thread::new("kid", "x", Path::new("/tmp"), vec!["ada".into()]);

    thread.of = Some("parent".into());
    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();

    let (harness_tx, _) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), harness_tx);
    let before = host.family_waits();

    host.kid.turns = 1;

    assert_eq!((before, host.family_waits()), (false, true));

    let _ = std::fs::remove_dir_all(store::thread_dir(&thread.id));
}
