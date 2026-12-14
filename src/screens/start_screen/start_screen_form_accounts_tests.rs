use super::*;

/// The agent form of a new agent NAME on its harness field, with Claude Code and Codex installed.
fn harness_field(name: &str) -> App {
    let mut app = test_app();

    app.run(Act::NewAgent);
    type_text(&mut app, name);
    key(&mut app, KeyCode::Down, KeyModifiers::NONE);

    form(&mut app).harnesses = [("claude", "Claude Code", "claude"), ("codex", "Codex", "codex")]
        .map(|(name, label, bin)| (name.to_string(), label.to_string(), bin.to_string()))
        .to_vec();

    app
}

fn form(app: &mut App) -> &mut AgentForm {
    match &mut app.overlays.modal {
        Some(Modal::Agent(file)) => file,
        _ => panic!("0 agent form"),
    }
}

#[test]
fn an_account_is_a_row_of_the_harness_dropdown_and_keeps_its_model() {
    let account = crate::engine::accounts::dir("claude", "tst-form-work");

    std::fs::create_dir_all(&account).unwrap();
    let mut app = harness_field("vex");

    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let out = dump(&mut app, 120, 44);

    assert!(out.contains("Claude Code · tst-form-work"), "{out}");

    // type the account: enter picks it → the claude models
    type_text(&mut app, "tst-form-work");
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);

    assert_eq!(form(&mut app).harness.text(), "claude@tst-form-work");
    assert!(
        form(&mut app)
            .pick
            .as_ref()
            .is_some_and(|pick| pick.model && pick.harness == "claude")
    );

    type_text(&mut app, "opus");
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);

    assert_eq!(form(&mut app).harness_model(), "claude@tst-form-work/opus");

    // back to the own login: the model stays
    form(&mut app).set_harness("claude");

    assert_eq!(form(&mut app).harness_model(), "claude/opus");

    std::fs::remove_dir_all(account).unwrap();
}

#[test]
fn a_typed_new_account_is_offered_with_its_sign_in() {
    let mut app = harness_field("kit");

    form(&mut app).harness.load_text("codex@tst-fresh/gpt-5.5");
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let out = dump(&mut app, 120, 44);

    assert!(out.contains("new · sign-in on save"), "{out}");
    assert_eq!(form(&mut app).login(), "codex@tst-fresh");

    // another account of codex: the model stays; another harness: the model goes
    form(&mut app).set_harness("codex");

    assert_eq!(form(&mut app).harness.text(), "codex/gpt-5.5");

    form(&mut app).set_harness("claude@tst-fresh");

    assert_eq!(form(&mut app).harness_model(), "claude@tst-fresh");
}

#[test]
fn an_agent_saved_on_an_account_without_login_suspends_for_its_sign_in() {
    let mut app = test_app();

    app.sign_in_if_new("codex@tst-nologin/gpt-5.5");

    let Some(Suspend::SignIn { provider, name }) = app.suspend.take() else {
        panic!("0 sign-in suspend");
    };

    assert_eq!((provider.as_str(), name.as_str()), ("codex", "tst-nologin"));

    app.account_sign_in_ended(&provider, &name, Err("`codex login` ended with 1".into()));
    let screen = drawn(&mut app, 160, 30);

    assert!(
        screen.contains("codex account tst-nologin: `codex login` ended with 1"),
        "{screen}"
    );

    let auth = crate::engine::accounts::dir("codex", "tst-nologin").join("auth.json");

    std::fs::create_dir_all(auth.parent().unwrap()).unwrap();
    std::fs::write(&auth, "{}").unwrap();
    app.sign_in_if_new("codex@tst-nologin");

    assert!(app.suspend.is_none(), "signed in: 0 sign-in");

    app.account_sign_in_ended(&provider, &name, Ok(true));
    let screen = drawn(&mut app, 160, 30);

    assert!(screen.contains("codex account tst-nologin signed in"), "{screen}");

    std::fs::remove_dir_all(auth.parent().unwrap()).unwrap();
}

#[test]
fn plus_claude_code_on_a_space_page_suspends_codehead_for_the_sign_in() {
    let spaces = crate::infra::fixture::temp_dir("app-space-sign-in").join("spaces");
    let mut app = test_app();

    std::fs::create_dir_all(&spaces).unwrap();
    std::fs::write(spaces.join("appspace.toml"), "name = \"appspace\"\ncolor = \"sky\"\n").unwrap();
    app.switch_tab(Tab::Settings);

    let settings = app.settings.as_mut().unwrap();

    settings.spaces = crate::features::settings::spaces::SpacesTab::new(spaces);
    settings.sub = crate::features::settings::Sub::Spaces;
    settings.rail = false;
    app.tabs_focus = false;

    // name, color, + add folder, user, owners, ssh key, git identity, + Claude Code
    for _ in 0..7 {
        key(&mut app, KeyCode::Down, KeyModifiers::NONE);
    }

    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);

    let Some(Suspend::SignIn { provider, name }) = app.suspend.take() else {
        panic!("0 sign-in suspend");
    };

    assert_eq!((provider.as_str(), name.as_str()), ("claude", "appspace"));

    app.account_sign_in_ended(&provider, &name, Err("`claude setup-token` ended with 1".into()));
    let screen = drawn(&mut app, 160, 30);

    assert!(
        screen.contains("✕ claude@appspace · `claude setup-token` ended with 1"),
        "{screen}"
    );
}
