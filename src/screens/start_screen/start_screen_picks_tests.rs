use super::*;

/// 0 default agent: a new thread's form picks 0 agents, and its start asks for 1.
#[test]
fn a_new_thread_picks_0_agents_and_its_start_asks_for_an_agent() {
    let mut app = test_app();

    app.clear_task();
    app.compose.screen = Screen::Compose;
    app.compose.field = Field::Prompt;
    type_text(&mut app, "fix the login bug");

    assert!(app.compose.picks.is_empty(), "{:?}", app.compose.picks);

    key(&mut app, KeyCode::Enter, KeyModifiers::CONTROL);
    let screen = drawn(&mut app, 120, 40);

    assert!(screen.contains("pick an agent"), "{screen}");
    assert!(app.outcome.is_none(), "0 picks: 0 thread starts");
    assert!(app.compose.field == Field::Agents);
}
