use super::*;

fn tab(servers: Vec<Server>, natives: Vec<Native>) -> McpTab {
    let mut mcp_tab = McpTab::new();

    mcp_tab.servers = servers;
    mcp_tab.natives = natives;
    mcp_tab.statuses = BTreeMap::new();
    mcp_tab.agents = Vec::new();

    mcp_tab
}

fn native(harness: &str, name: &str, source: &str, state: &str) -> Native {
    Native {
        harness: harness.into(),
        name: name.into(),
        source: source.into(),
        target: String::new(),
        status: Status {
            state: state.into(),
            ..Default::default()
        },
    }
}

#[test]
fn rows_group_by_source_with_needs_action_first() {
    let text = Server {
        name: "files".into(),
        kind: "stdio".into(),
        command: Some("npx".into()),
        auto_allow: true,
        ..Default::default()
    };
    let mcp_tab = tab(
        vec![text],
        vec![
            native("claude", "claude.ai Linear", "claudeai", "connected"),
            native("claude", "plugin:general:figma", "plugin", "needs-auth"),
            native("claude", "local-db", "user", "failed"),
        ],
    );
    let (items, actions) = mcp_tab.items();

    assert_eq!(actions, 2, "{items:#?}");
    assert_eq!(items[0].group, "needs action");

    let groups: Vec<&str> = items[actions..].iter().map(|item| item.group).collect();

    assert_eq!(
        groups,
        [
            "codehead · every harness",
            "Claude Code · own config",
            "claude.ai connectors · Claude Code only",
            "Claude Code plugins · Claude Code only"
        ]
    );
    assert!(items[1].action.contains("sign") || items[0].action.contains("sign"));
}

#[test]
fn connectors_never_connected_go_to_unused_not_needs_action() {
    let mut mcp_tab = tab(
        Vec::new(),
        vec![
            native("claude", "claude.ai Linear", "claudeai", "needs-auth"),
            native("claude", "claude.ai Box", "claudeai", "needs-auth"),
        ],
    );

    mcp_tab.ever.insert("claude.ai Linear".into());
    let (items, actions) = mcp_tab.items();

    assert_eq!(actions, 1, "{items:#?}");
    assert_eq!(items[0].name, "claude.ai Linear");

    let box_row = items.iter().find(|item| item.name == "claude.ai Box").unwrap();

    assert_eq!((box_row.group, box_row.action.as_str()), (UNUSED, ""));
    assert_eq!(items.last().unwrap().group, UNUSED);
}

#[test]
fn the_filter_keeps_fuzzy_matches_of_names_and_groups() {
    let mut mcp_tab = tab(
        Vec::new(),
        vec![
            native("claude", "claude.ai Linear", "claudeai", "connected"),
            native("claude", "claude.ai Slack", "claudeai", "connected"),
            native("codex", "docs", "config", "unknown"),
        ],
    );

    mcp_tab.filter.set_text("slk");

    assert_eq!(
        mcp_tab
            .items()
            .0
            .iter()
            .map(|item| item.name.as_str())
            .collect::<Vec<_>>(),
        ["claude.ai Slack"]
    );

    mcp_tab.filter.set_text("codex");

    assert_eq!(
        mcp_tab
            .items()
            .0
            .iter()
            .map(|item| item.name.as_str())
            .collect::<Vec<_>>(),
        ["docs"]
    );
}

#[test]
fn a_harness_failure_marks_a_codehead_server() {
    let server = Server {
        name: "web".into(),
        kind: "http".into(),
        url: Some("https://w/mcp".into()),
        auto_allow: true,
        ..Default::default()
    };
    let mut mcp_tab = tab(vec![server], Vec::new());
    let mut statuses = BTreeMap::new();

    statuses.insert(
        "web".to_string(),
        Status {
            state: "failed".into(),
            error: "harness: 0 HTTP MCP support (ACP mcpCapabilities.http)".into(),
            source: "codehead".into(),
            ..Default::default()
        },
    );
    mcp_tab.statuses.insert("codex".into(), statuses);
    let (items, actions) = mcp_tab.items();

    assert_eq!(actions, 1);
    assert!(
        items[0].action.starts_with("Codex: harness: 0 HTTP"),
        "{}",
        items[0].action
    );

    let Modal::Info { lines, .. } = super::info_for(&items[0], &mcp_tab) else {
        panic!()
    };

    assert!(
        lines
            .iter()
            .any(|line| line.contains("codex mcp add web --url https://w/mcp")),
        "{lines:#?}"
    );
}

#[test]
fn the_edit_form_builds_stdio_and_http_servers() {
    let mut form = EditForm::of(None);

    form.name.set_text("fs");
    form.target.set_text("npx -y '@m/server fs' /tmp");
    form.secrets.set_text("TOKEN=abc\n\nOTHER=${X}\n");
    let stdio = super::server(&form).unwrap();

    assert_eq!(
        (stdio.command.as_deref(), stdio.args.clone()),
        (
            Some("npx"),
            vec!["-y".to_string(), "@m/server fs".into(), "/tmp".into()]
        )
    );
    assert_eq!(stdio.env.len(), 2);
    assert!(stdio.check().is_ok());

    form.kind = 1;
    form.target.set_text("https://x/mcp");
    form.secrets.set_text("Authorization=${TOK}");
    let http = super::server(&form).unwrap();

    assert_eq!(
        (http.kind.as_str(), http.url.as_deref(), http.headers.len()),
        ("http", Some("https://x/mcp"), 1)
    );

    form.secrets.set_text("no-equals");

    assert!(super::server(&form).is_err());

    // an edit shows references, never resolved values
    let back = EditForm::of(Some(&http));

    assert_eq!(back.secrets.text(), "Authorization=${TOK}");
}

/// The tab with this machine's harness lists: `cargo test live_lists -- --ignored --nocapture`.
#[test]
#[ignore = "requires local harness CLI configuration"]
fn live_lists_render() {
    let found = mcp_list::refresh();
    let mut mcp_tab = tab(Vec::new(), found.natives);

    mcp_tab.jobs.cli_errors = found.errors;
    mcp_tab.ever = read_ever(&crate::infra::config::home().join(".claude.json"));
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 50)).unwrap();

    term.draw(|frame| mcp_tab.draw(frame, frame.area(), true)).unwrap();
    let buffer = term.backend().buffer().clone();

    let screen: Vec<String> = (0..50)
        .map(|y| {
            (0..120)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect();

    println!("{}", screen.join("\n"));

    assert!(screen.iter().any(|line| line.contains("needs action")));
}

#[test]
fn env_references_need_no_keychain() {
    let mut server = Server {
        name: "x".into(),
        kind: "stdio".into(),
        command: Some("a".into()),
        auto_allow: true,
        ..Default::default()
    };

    server.env.insert("K".into(), "${VAR}".into());

    assert!(secure(&mut server).is_ok());
    assert_eq!(server.env["K"], "${VAR}");
}

fn screen(mcp_tab: &mut McpTab) -> String {
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 20)).unwrap();

    term.draw(|frame| mcp_tab.draw(frame, frame.area(), true)).unwrap();
    let buffer = term.backend().buffer().clone();

    (0..20)
        .map(|y| (0..120).map(|x| buffer[(x, y)].symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn l_on_a_needs_sign_in_row_hands_the_sign_in_to_the_terminal() {
    let mut mcp_tab = tab(
        Vec::new(),
        vec![native("claude", "plugin:general:figma", "plugin", "needs-auth")],
    );

    mcp_tab.filter.set_text("figma");
    mcp_tab.key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE));

    assert_eq!(
        mcp_tab.take_login(),
        Some(Login {
            name: "plugin:general:figma".into(),
            argv: ["claude", "mcp", "login", "plugin:general:figma"]
                .map(String::from)
                .to_vec(),
        })
    );
    assert!(mcp_tab.take_login().is_none(), "1 sign-in per l");
    assert!(!mcp_tab.updating(), "0 background sign-in");
    assert!(screen(&mut mcp_tab).contains("signing in to plugin:general:figma in the terminal"));

    mcp_tab.login_ended(&login("claude", "plugin:general:figma"), Ok(false));

    assert!(screen(&mut mcp_tab).contains("plugin:general:figma: sign-in failed"));
}

#[test]
fn l_on_a_codehead_server_starts_0_sign_in() {
    let files = Server {
        name: "files".into(),
        kind: "stdio".into(),
        command: Some("npx".into()),
        ..Default::default()
    };
    let mut mcp_tab = tab(vec![files], Vec::new());

    mcp_tab.key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE));

    assert!(mcp_tab.take_login().is_none());
    assert!(screen(&mut mcp_tab).contains("l: sign in works on a harness's own server"));
}

#[test]
fn a_sign_in_shows_checking_until_the_refresh_tells_connected() {
    let mut mcp_tab = tab(
        Vec::new(),
        vec![native("claude", "plugin:general:linear", "plugin", "needs-auth")],
    );

    mcp_tab.login_ended(&login("claude", "plugin:general:linear"), Ok(true));
    let drawn = screen(&mut mcp_tab);

    assert!(drawn.contains("signed in · checking the connection"), "{drawn}");
    assert!(!drawn.contains("needs action"), "{drawn}");

    let found = mcp_list::Found {
        natives: vec![native("claude", "plugin:general:linear", "plugin", "connected")],
        errors: Vec::new(),
    };
    let _ = mcp_tab.jobs.tx.send(Msg::Refreshed(found));

    assert!(mcp_tab.poll());

    let drawn = screen(&mut mcp_tab);

    assert!(drawn.contains("plugin:general:linear: connected"), "{drawn}");
    assert!(mcp_tab.checking.is_none());
}

fn login(harness: &str, name: &str) -> Login {
    Login {
        name: name.into(),
        argv: mcp_list::login_command(harness, name).unwrap(),
    }
}

fn oauth_server(name: &str) -> Server {
    Server {
        name: name.into(),
        kind: "http".into(),
        url: Some("https://mcp.linear.app/mcp".into()),
        oauth: true,
        ..Default::default()
    }
}

#[test]
fn l_on_a_codehead_oauth_server_runs_codeheads_own_sign_in() {
    let mut mcp_tab = tab(vec![oauth_server("linear")], Vec::new());

    mcp_tab.key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE));
    let login = mcp_tab.take_login().expect("a sign-in");

    assert_eq!(login.name, "linear");
    assert_eq!(login.argv[1..], ["mcp-login".to_string(), "linear".into()]);
}

#[test]
fn i_on_a_plugin_server_offers_a_copy_with_codeheads_sign_in() {
    let mut plugin = native("claude", "plugin:general:linear", "plugin", "connected");

    plugin.target = "https://mcp.linear.app/mcp (HTTP)".into();
    let mut mcp_tab = tab(Vec::new(), vec![plugin]);

    mcp_tab.filter.set_text("linear");
    mcp_tab.key(KeyEvent::new(KeyCode::Char('i'), KeyModifiers::NONE));

    assert!(
        matches!(&mcp_tab.modal, Some(Modal::Confirm { text, .. }) if text.starts_with("copy plugin:general:linear")),
        "a copy, never a removal from Claude Code"
    );
}

#[test]
fn a_plugin_or_connector_copy_is_an_oauth_server_with_a_short_name() {
    let plugin = super::edit::copied("plugin:general:linear", "https://mcp.linear.app/mcp (HTTP)");
    let connector = super::edit::copied("claude.ai Slack", "https://mcp.slack.com/mcp");

    assert_eq!(
        (plugin.name.as_str(), plugin.url.as_deref(), plugin.oauth),
        ("linear", Some("https://mcp.linear.app/mcp"), true)
    );
    assert_eq!(connector.name, "Slack");
    assert!(plugin.check().is_ok());
}

#[test]
fn the_edit_form_keeps_the_oauth_kind() {
    let mut form = EditForm::of(Some(&oauth_server("linear")));

    assert_eq!(form.kind, OAUTH);

    form.target.set_text("https://mcp.linear.app/mcp");
    let server = super::server(&form).unwrap();

    assert_eq!((server.kind.as_str(), server.oauth), ("http", true));

    form.kind = 1;

    assert!(!super::server(&form).unwrap().oauth);
}

#[test]
fn the_edit_form_takes_clicks_on_its_types_and_its_auto_allow_box() {
    let mut mcp_tab = tab(Vec::new(), Vec::new());

    mcp_tab.modal = Some(Modal::Edit(Box::new(EditForm::of(None))));
    let drawn = screen(&mut mcp_tab);

    assert!(drawn.contains("☑ its tools run without an ask"), "{drawn}");
    assert!(drawn.contains("secrets: 1 KEY=value per line"), "{drawn}");
    assert!(drawn.contains("ctrl+s: save"), "{drawn}");

    for target in [2, KINDS.len()] {
        let (rect, _) = mcp_tab.modal_hits[target];

        mcp_tab.mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: rect.x + 1,
            row: rect.y,
            modifiers: KeyModifiers::NONE,
        });
    }

    let Some(Modal::Edit(form)) = &mcp_tab.modal else {
        panic!("the form stays open");
    };

    assert_eq!((KINDS[form.kind], form.auto_allow), ("sse", false));
}

fn press(mcp_tab: &mut McpTab, code: KeyCode) {
    mcp_tab.key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn stdio(name: &str) -> Server {
    Server {
        name: name.into(),
        kind: "stdio".into(),
        command: Some("npx".into()),
        args: vec!["-y".into(), "a b".into()],
        env: BTreeMap::from([("K".to_string(), "${VAR}".to_string())]),
        auto_allow: true,
        ..Default::default()
    }
}

/// Another codehead added a server after this tab loaded: no save of this tab drops it.
#[test]
fn every_save_keeps_the_servers_another_codehead_added() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let names = || -> Vec<String> { servers::load().unwrap().into_iter().map(|server| server.name).collect() };

    servers::save(&[stdio("mine"), stdio("theirs")]).unwrap();
    let mut mcp_tab = tab(vec![stdio("mine")], Vec::new());

    super::toggle_allow(&mut mcp_tab);

    let toggled = servers::load().unwrap();
    let mut renamed = stdio("renamed");

    renamed.auto_allow = false;
    let after_edit = super::edit::commit_edit(renamed, Some(&stdio("mine")));
    let after_rename = names();
    let refused = super::edit::commit_edit(stdio("theirs"), Some(&stdio("renamed")));

    mcp_tab.run(Then::Delete("renamed".into()));
    let after_delete = names();

    servers::save(&[]).unwrap();

    assert_eq!(toggled.len(), 2);
    assert!(!toggled[0].auto_allow);
    assert!(after_edit.is_ok());
    assert_eq!(after_rename, ["renamed", "theirs"]);
    assert!(refused.is_err(), "a taken name");
    assert_eq!(after_delete, ["theirs"]);
}

#[test]
fn an_edit_of_another_field_keeps_the_words_of_the_command() {
    let mut form = EditForm::of(Some(&stdio("fs")));

    form.name.set_text("files");

    assert_eq!(super::server(&form).unwrap().args, ["-y", "a b"]);

    form.target.set_text("npx -y c");

    assert_eq!(super::server(&form).unwrap().args, ["-y", "c"]);
}

#[test]
fn a_failed_server_opens_in_the_edit_form_with_e() {
    let mut mcp_tab = tab(vec![stdio("fs")], Vec::new());
    let failed = Status {
        state: "failed".into(),
        error: "HTTP 500".into(),
        source: "codehead".into(),
        ..Default::default()
    };

    mcp_tab
        .statuses
        .insert("codehead".into(), BTreeMap::from([("fs".to_string(), failed)]));
    press(&mut mcp_tab, KeyCode::Enter);
    let drawn = screen(&mut mcp_tab);

    assert!(drawn.contains("e: edit · enter / esc: close"), "{drawn}");

    press(&mut mcp_tab, KeyCode::Char('e'));

    assert!(matches!(&mcp_tab.modal, Some(Modal::Edit(form)) if form.name.text() == "fs"));
}

#[test]
fn codeheads_own_sign_in_never_waits_for_a_harness_list() {
    let mut mcp_tab = tab(
        vec![oauth_server("linear")],
        vec![native("codex", "linear", "config", "needs-auth")],
    );

    mcp_tab.login_ended(&login("codehead", "linear"), Ok(true));

    assert!(mcp_tab.checking.is_none());
    assert_eq!(mcp_tab.natives[0].status.state, "needs-auth");
}

#[test]
fn a_failed_save_comes_back_after_the_modal_that_is_open() {
    let mut mcp_tab = tab(Vec::new(), Vec::new());
    let mut form = EditForm::of(None);

    form.name.set_text("fs");
    mcp_tab.modal = Some(Modal::Edit(Box::new(EditForm::of(None))));
    let _ = mcp_tab
        .jobs
        .tx
        .send(Msg::Saved(Box::new(form), Err("0 keychain".into())));

    mcp_tab.poll();

    assert!(matches!(&mcp_tab.modal, Some(Modal::Edit(open)) if open.name.text().is_empty()));

    press(&mut mcp_tab, KeyCode::Esc);
    mcp_tab.poll();

    assert!(matches!(&mcp_tab.modal, Some(Modal::Edit(open)) if open.name.text() == "fs"));
}

#[test]
fn a_changed_type_or_box_asks_before_esc_drops_it() {
    let mut form = EditForm::of(Some(&stdio("fs")));

    assert!(!form.edited());

    form.auto_allow = false;

    assert!(form.edited());

    form.auto_allow = true;
    form.kind += 1;

    assert!(form.edited());
}
