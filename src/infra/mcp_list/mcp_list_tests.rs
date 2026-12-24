use super::*;
use serde_json::json;

#[test]
fn claude_list_lines_parse_with_states_sources_and_errors() {
    let text = "Checking MCP server health…\n\nclaude.ai Linear: https://mcp.linear.app/mcp - ✔ Connected\nclaude.ai Box: https://mcp.box.com - ! Needs authentication\nplugin:general:domerge: https://d.dev/mcp (HTTP) - ✘ Failed to connect — HTTP 525: Error POSTing\nfiles: npx -y fs /tmp - ⏸ Pending approval\n";
    let natives = parse_claude(text);

    assert_eq!(natives.len(), 4, "{natives:#?}");
    assert_eq!(
        (
            natives[0].name.as_str(),
            natives[0].source.as_str(),
            natives[0].status.state.as_str()
        ),
        ("claude.ai Linear", "claudeai", "connected")
    );
    assert_eq!(natives[1].status.state, "needs-auth");
    assert_eq!(
        (
            natives[2].name.as_str(),
            natives[2].source.as_str(),
            natives[2].status.state.as_str()
        ),
        ("plugin:general:domerge", "plugin", "failed")
    );
    assert_eq!(natives[2].target, "https://d.dev/mcp (HTTP)");
    assert!(
        natives[2].status.error.starts_with("HTTP 525"),
        "{}",
        natives[2].status.error
    );
    assert_eq!(
        (natives[3].source.as_str(), natives[3].status.state.as_str()),
        ("user", "pending")
    );
}

#[test]
fn codex_json_and_opencode_text_parse() {
    let natives = parse_codex(
        r#"[{"name":"docs","transport":{"type":"stdio","command":"npx","args":["-y","d"]},"enabled":true},{"name":"web","url":"https://w/mcp","enabled":false}]"#,
    );

    assert_eq!(natives.len(), 2);
    assert_eq!(
        (natives[0].target.as_str(), natives[0].status.state.as_str()),
        ("npx -y d", "unknown")
    );
    assert_eq!(
        (natives[1].target.as_str(), natives[1].status.state.as_str()),
        ("https://w/mcp", "off")
    );
    assert_eq!(parse_codex("[]"), [] as [crate::infra::mcp_list::Native; 0]);
    assert_eq!(
        parse_opencode("No MCP servers configured\n"),
        [] as [crate::infra::mcp_list::Native; 0]
    );

    let natives = parse_opencode("● ✓ sentry connected\n● ✗ jira failed: 401\n");

    assert_eq!(
        natives
            .iter()
            .map(|native| (native.name.as_str(), native.status.state.as_str()))
            .collect::<Vec<_>>(),
        [("sentry", "connected"), ("jira", "failed")]
    );
}

#[test]
fn entries_become_codehead_servers() {
    let server = from_json("fs", &sample());

    assert_eq!(
        (
            server.kind.as_str(),
            server.command.as_deref(),
            server.args.len(),
            server.env["K"].as_str()
        ),
        ("stdio", Some("npx"), 2, "v")
    );

    let http = from_json(
        "w",
        &json!({"type": "http", "url": "https://w/mcp", "headers": {"Authorization": "Bearer x"}}),
    );

    assert_eq!((http.kind.as_str(), http.headers.len()), ("http", 1));
    assert_eq!(
        from_json("c", &json!({"type": "streamable_http", "url": "https://c"})).kind,
        "http"
    );
    assert_eq!(
        login_command("opencode", "x").unwrap(),
        ["opencode", "mcp", "auth", "x"]
    );
    assert!(login_command("goose", "x").is_none());
}

#[test]
fn probe_counts_the_tools_of_a_stdio_server() {
    // a tiny MCP server in sh: the init reply, then the tool list
    let script = r#"read a; echo '{"jsonrpc":"2.0","id":1,"result":{"capabilities":{}}}'; read b; read c; echo '{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"a"},{"name":"b"},{"name":"c"}]}}'; sleep 1"#;
    let server = Server {
        name: "t".into(),
        kind: "stdio".into(),
        command: Some("sh".into()),
        args: vec!["-c".into(), script.into()],
        auto_allow: true,
        ..Default::default()
    };
    let status = probe(&server);

    assert_eq!(
        (status.state.as_str(), status.tools),
        ("connected", Some(3)),
        "{status:?}"
    );

    let bad = Server {
        command: Some("/nonexistent/x".into()),
        ..server
    };

    assert_eq!(probe(&bad).state, "failed");
}

/// A server may ask something itself, with the same id, before it replies.
#[test]
fn a_servers_own_request_is_not_its_reply() {
    let tools = probe::probe_http(|body, _| {
        let id = &serde_json::from_str::<Value>(body).unwrap()["id"];
        let ping = json!({"jsonrpc": "2.0", "id": id, "method": "ping"});
        let reply = json!({"jsonrpc": "2.0", "id": id, "result": {"tools": [{"name": "a"}, {"name": "b"}]}});

        Ok((vec![ping, reply], String::new()))
    });

    assert_eq!(tools, Ok(2));
}

/// A line break in a header would add options to curl's config.
#[test]
fn a_header_with_a_line_break_is_refused() {
    let server = Server {
        url: Some("http://127.0.0.1:1/".into()),
        headers: [("X-Key".to_string(), "a\nurl = \"file:///etc/hostname\"".to_string())].into(),
        ..Default::default()
    };

    let error = post(&server, "{}", None).unwrap_err();

    assert!(error.contains("control character"), "{error}");
}

#[test]
fn an_http_server_without_headers_comes_in_with_codeheads_oauth() {
    let bare = from_json("linear", &json!({"type": "http", "url": "https://mcp.linear.app/mcp"}));
    let keyed = from_json(
        "api",
        &json!({"type": "http", "url": "https://x/mcp", "headers": {"Authorization": "Bearer k"}}),
    );
    let local = from_json("fs", &json!({"command": "npx"}));

    assert!(bare.oauth);
    assert!(!keyed.oauth);
    assert!(!local.oauth);
}

#[test]
fn a_codehead_server_signs_in_with_codehead_itself() {
    let argv = login_command("codehead", "linear").unwrap();

    assert_eq!(argv[1..], ["mcp-login".to_string(), "linear".into()]);
}

#[test]
fn codex_header_vars_come_in_as_references() {
    let server = from_json(
        "w",
        &json!({"url": "https://w/mcp", "bearer_token_env_var": "TOK", "env_http_headers": {"X-Key": "KEY"}}),
    );

    assert_eq!(server.headers["Authorization"], "Bearer ${TOK}");
    assert_eq!(server.headers["X-Key"], "${KEY}");
    assert!(!server.oauth);
}

#[test]
fn a_name_never_decides_an_opencode_servers_state() {
    let natives = parse_opencode("● ✓ login-docs connected\n● ✓ offline\n");
    let states: Vec<&str> = natives.iter().map(|native| native.status.state.as_str()).collect();

    assert_eq!(states, ["connected", "connected"]);
}

/// `npx` starts the server as its child: a probe leaves none of them behind.
#[test]
fn a_probe_ends_the_children_of_the_server_too() {
    let dir = crate::infra::fixture::temp_dir("mcp-probe");
    let pid_file = dir.join("pid");
    let script = format!(
        r#"sleep 60 & echo $! > {}; read a; echo '{{"jsonrpc":"2.0","id":1,"error":{{"message":"port 4014"}}}}'; wait"#,
        pid_file.display()
    );
    let server = Server {
        name: "t".into(),
        kind: "stdio".into(),
        command: Some("sh".into()),
        args: vec!["-c".into(), script],
        ..Default::default()
    };

    let status = probe(&server);
    let pid: i32 = std::fs::read_to_string(&pid_file).unwrap().trim().parse().unwrap();
    let started = std::time::Instant::now();

    // SAFETY: signal 0 only asks whether the process lives.
    while unsafe { libc::kill(pid, 0) } == 0 && started.elapsed().as_secs() < 5 {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }

    assert_eq!(status.state, "failed", "a 401 in a text is no sign-in: {status:?}");

    // SAFETY: as above.
    assert_ne!(unsafe { libc::kill(pid, 0) }, 0, "the child lives on");

    let _ = std::fs::remove_dir_all(&dir);
}
