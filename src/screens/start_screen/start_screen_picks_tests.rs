use super::*;

fn agent(name: &str) -> crate::domain::agents::Agent {
    crate::domain::agents::Agent {
        name: name.into(),
        harness: "claude".into(),
        ..Default::default()
    }
}

/// 1 agent on the machine: nothing to choose, a new form has it picked.
#[test]
fn the_only_agent_is_picked() {
    let mut app = test_app();

    app.agent_list.agents = vec![agent("amon")];
    app.clear_task();

    assert_eq!(app.compose.picks, ["amon"]);
}

/// 0 default agent: a new thread's form picks 0 agents, and its start asks for 1.
#[test]
fn a_new_thread_picks_0_agents_and_its_start_asks_for_an_agent() {
    let mut app = test_app();

    // its own folder: 0 last start of another test
    app.cfg.cwd = "/picks/0-starts".into();
    app.agent_list.agents = vec![agent("amon"), agent("nova")];
    app.clear_task();
    app.compose.screen = Screen::Compose;
    app.compose.field = Field::Prompt;
    type_text(&mut app, "fix the login bug");

    assert!(app.compose.picks.is_empty(), "{:?}", app.compose.picks);

    key(&mut app, KeyCode::Enter, KeyModifiers::CONTROL);
    let screen = drawn(&mut app, 120, 40);

    assert!(screen.contains("0 picked · the 1st pick leads"), "{screen}");
    assert!(app.outcome.is_none(), "0 picks: 0 thread starts");
    assert_eq!(app.compose.field, Field::Agents);
}
