use super::*;

/// A session of AGENT on HOST: a `sleep`, BUSY or idle.
fn live(busy: bool) -> Live {
    use std::os::unix::process::CommandExt;

    let child = std::process::Command::new("sleep")
        .arg("30")
        .stdin(std::process::Stdio::piped())
        .process_group(0)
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

fn saved_thread() -> store::Thread {
    let mut thread = store::Thread::new("t", "task", Path::new("/tmp"), vec!["ada".into(), "bob".into()]);

    thread.sessions.insert("ada".into(), "session-1".into());
    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    thread
}

/// `>sandbox` on an idle agent: its session ends, the record lists it, its session id stays for
/// the resume; again: back in the sandbox.
#[test]
fn the_owner_lets_an_idle_agent_out_of_the_sandbox_and_back_in() {
    let thread = saved_thread();
    let (htx, _harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);

    host.sessions.insert("ada".into(), live(false));

    let out = host.cmd(&json!({"op": "sandbox", "agent": "ada", "out": true}));
    let record = store::load(&thread.id).unwrap();

    assert!(out.is_ok(), "{out:?}");
    assert!(!host.sessions.contains_key("ada"), "the idle session ends");
    assert_eq!(record.unsandboxed, ["ada"]);
    assert_eq!(record.sessions.get("ada").map(String::as_str), Some("session-1"));

    let back = host.cmd(&json!({"op": "sandbox", "agent": "ada", "out": false}));

    assert!(back.is_ok(), "{back:?}");
    assert_eq!(store::load(&thread.id).unwrap().unsandboxed, Vec::<String>::new());

    let _ = store::delete(&thread.id);
}

/// A busy agent keeps its box and its turn; an agent not on the thread: 0 change.
#[test]
fn a_busy_agent_or_a_stranger_stays_as_it_is() {
    let thread = saved_thread();
    let (htx, _harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);

    host.sessions.insert("ada".into(), live(true));

    let busy = host.cmd(&json!({"op": "sandbox", "agent": "ada", "out": true}));
    let stranger = host.cmd(&json!({"op": "sandbox", "agent": "eve", "out": true}));

    assert_eq!(busy, Err("ada is mid-turn".to_string()));
    assert!(stranger.is_err());
    assert!(host.sessions.contains_key("ada"), "the turn goes on");
    assert_eq!(store::load(&thread.id).unwrap().unsandboxed, Vec::<String>::new());

    if let Some(mut live) = host.sessions.remove("ada") {
        live.session.kill();
    }

    let _ = store::delete(&thread.id);
}

/// The owner moved ada to another account mid-session: its windows and $ still go to the login
/// its process runs.
#[test]
fn usage_goes_to_the_login_the_session_runs() {
    let thread = saved_thread();
    let (htx, _harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);
    let mut session = live(false);

    session.login = "claude@tst-started".into();
    host.sessions.insert("ada".into(), session);
    let key = events::usage_key("ada", &host);

    assert_eq!(key.as_deref(), Some("claude@tst-started"));

    if let Some(mut live) = host.sessions.remove("ada") {
        live.session.kill();
    }

    let _ = store::delete(&thread.id);
}
