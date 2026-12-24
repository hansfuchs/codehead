use super::*;

#[test]
pub(crate) fn subscribers_get_live_text_then_chunks_and_wakes() {
    let (server, client) = UnixStream::pair().unwrap();
    let (tx, rx) = mpsc::channel::<Input>();

    std::thread::spawn(move || serve(server, &tx, "t"));
    let mut writer = client.try_clone().unwrap();

    // 0 token: refused; the owner's key: subscribed
    writeln!(writer, "{}", json!({"op": "subscribe"})).unwrap();
    writeln!(
        writer,
        "{}",
        crate::engine::auth::signed("", &json!({"op": "subscribe"}))
    )
    .unwrap();

    let Ok(Input::Subscribe(subscriber)) = rx.recv_timeout(Duration::from_secs(10)) else {
        panic!("0 subscribe")
    };

    let (htx, harness_rx) = mpsc::channel();
    let mut host = test_host("t".into(), htx);

    host.live.insert("ada".into(), "Hel".into());
    host.subscribe(subscriber);
    host.harness("ada".into(), Out::Delta("lo".into()));
    host.push(&json!({"op": "wake"}));
    let mut reader = BufReader::new(client);

    let mut next_line = || {
        let mut line = String::new();

        reader.read_line(&mut line).unwrap();
        serde_json::from_str::<Value>(&line).unwrap()
    };

    assert_eq!(next_line()["ok"], false);
    assert_eq!(next_line()["ok"], true);
    assert_eq!(next_line(), json!({"op": "live", "agent": "ada", "text": "Hel"}));
    assert_eq!(next_line(), json!({"op": "delta", "agent": "ada", "text": "lo"}));
    assert_eq!(next_line(), json!({"op": "wake"}));
    assert_eq!(host.live["ada"], "Hello");

    drop(harness_rx);
}

#[test]
pub(crate) fn mentions_match_names_once_in_order() {
    let names = vec!["ada".to_string(), "bob".to_string(), "r2-d2".to_string()];

    assert_eq!(mentions("@bob look, then @Ada. @bob again", &names), vec!["bob", "ada"]);
    assert_eq!(mentions("mail me@ada.dev", &names), Vec::<String>::new());
    assert_eq!(mentions("ask @r2-d2!", &names), vec!["r2-d2"]);
    assert_eq!(mentions("@carol", &names), [] as [std::string::String; 0]);
}

#[test]
pub(crate) fn a_sandboxed_git_config_change_waits_for_the_owner_then_runs() {
    let repo = crate::infra::fixture::temp_dir("gate");

    std::process::Command::new("git")
        .env_remove(crate::infra::sandbox::MARK)
        .current_dir(&repo)
        .args(["init", "-q"])
        .status()
        .unwrap();

    let thread = store::Thread::new("t", "", &repo, vec!["ada".into()]);

    thread.save().unwrap();
    let (server, client) = UnixStream::pair().unwrap();
    let (tx, rx) = mpsc::channel::<Input>();
    let id = thread.id.clone();

    std::thread::spawn(move || serve(server, &tx, &id));
    let mut writer = client.try_clone().unwrap();
    let token = crate::engine::auth::agent_token(&thread.id, "ada").unwrap();
    let request = json!({"op": "remote", "tool": "git", "args": ["config", "core.sshCommand", "ssh -v"], "cwd": repo, "agent": "ada", "token": token});

    writeln!(writer, "{request}").unwrap();

    let Ok(Input::Gate(gate)) = rx.recv_timeout(Duration::from_secs(10)) else {
        panic!("0 gate")
    };

    let (htx, _harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);

    host.open_gate(gate);
    let ask = host.asks.keys().next().cloned().unwrap();

    host.cmd(&json!({"op": "answer", "id": ask, "allow": true})).unwrap();
    let mut line = String::new();

    BufReader::new(client).read_line(&mut line).unwrap();
    let reply: Value = serde_json::from_str(&line).unwrap();
    let value = std::process::Command::new("git")
        .env_remove(crate::infra::sandbox::MARK)
        .current_dir(&repo)
        .args(["config", "core.sshCommand"])
        .output()
        .unwrap();

    assert_eq!(reply["code"], 0, "{reply}");
    assert!(host.asks.is_empty() && host.gates.is_empty());
    assert_eq!(String::from_utf8_lossy(&value.stdout).trim(), "ssh -v");

    let _ = std::fs::remove_dir_all(&repo);
}

/// An agent's token allows its own ops under its own name only; another thread's host refuses it.
#[test]
pub(crate) fn an_agent_token_sends_only_agent_ops() {
    let (server, client) = UnixStream::pair().unwrap();
    let (tx, _rx) = mpsc::channel::<Input>();

    std::thread::spawn(move || serve(server, &tx, "auth-host-a"));
    let mut writer = client.try_clone().unwrap();
    let token = crate::engine::auth::agent_token("auth-host-a", "ada").unwrap();
    let other = crate::engine::auth::agent_token("auth-host-b", "ada").unwrap();

    writeln!(
        writer,
        "{}",
        json!({"op": "answer", "id": "gate-1", "allow": true, "token": token})
    )
    .unwrap();
    writeln!(writer, "{}", json!({"op": "subscribe", "token": token})).unwrap();
    writeln!(writer, "{}", json!({"op": "prompt", "text": "x", "token": other})).unwrap();
    let mut reader = BufReader::new(client);

    let mut next_line = || {
        let mut line = String::new();

        reader.read_line(&mut line).unwrap();
        serde_json::from_str::<Value>(&line).unwrap()
    };

    assert_eq!(next_line()["ok"], false);
    assert_eq!(next_line()["ok"], false);
    assert_eq!(next_line()["ok"], false);
}
