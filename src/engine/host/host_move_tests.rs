use super::*;

/// A harness that runs until killed, as AGENT's session: BUSY, mid-turn.
fn sleeper(busy: bool) -> Live {
    let child = std::process::Command::new("sleep")
        .arg("30")
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();

    Live {
        session: crate::engine::harness::Session::on(child),
        busy,
        interrupted: false,
        mcp: String::new(),
        access: String::new(),
        login: String::new(),
        signed: 0,
        exited: None,
        behind: super::compact::Behind::default(),
    }
}

fn move_request() -> Value {
    json!({"op": "move", "repo": "/repos/b", "branch": "task/new"})
}

/// An agent mid-turn: the move waits for its turn end; the record stays.
#[test]
fn a_move_is_refused_while_an_agent_is_mid_turn() {
    let thread = store::Thread::new("t", "task", Path::new("/repos/a"), vec!["ada".into(), "bob".into()]);

    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    let (htx, _harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);

    host.sessions.insert("ada".into(), sleeper(false));
    host.sessions.insert("bob".into(), sleeper(true));

    let refused = host.cmd(&move_request());

    assert_eq!(refused, Err("bob is mid-turn: move the thread after its turn".into()));
    assert_eq!(store::load(&thread.id).unwrap().dir, "/repos/a");
    assert_eq!(host.sessions.len(), 2, "0 session ends");

    for (_, mut live) in host.sessions.drain() {
        live.session.kill();
    }

    let _ = store::delete(&thread.id);
}

/// An idle thread: its sessions end (the next message resumes them in the new work dir), the
/// record points at the pending worktree, the log says where it went.
#[test]
fn a_move_ends_the_idle_sessions_and_points_the_thread_at_the_new_repo() {
    let thread = store::Thread::new("t", "task", Path::new("/repos/a"), vec!["ada".into()]);

    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    let (htx, _harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);

    host.sessions.insert("ada".into(), sleeper(false));

    let reply = host.cmd(&move_request()).unwrap();
    let stored = store::load(&thread.id).unwrap();
    let moved: Vec<Kind> = store::events(&thread.id)
        .into_iter()
        .filter(|event| matches!(event.kind, Kind::Moved { .. }))
        .map(|event| event.kind)
        .collect();

    assert_eq!(reply["branch"], "task/new");
    assert!(host.sessions.is_empty());
    assert_eq!(
        (
            stored.dir.as_str(),
            stored.repo.as_deref(),
            stored.worktree_pending.as_deref()
        ),
        ("/repos/b", Some("/repos/b"), Some("task/new"))
    );
    assert_eq!(
        moved,
        [Kind::Moved {
            repo: "/repos/b".into(),
            branch: "task/new".into(),
            from: "/repos/a".into(),
        }]
    );

    let _ = store::delete(&thread.id);
}
