use super::start_screen_tests::app_with;
use super::*;
use ratatui::backend::TestBackend;

fn press(app: &mut App, code: KeyCode) {
    let modifiers = if matches!(code, KeyCode::Left | KeyCode::Right) {
        KeyModifiers::SHIFT
    } else {
        KeyModifiers::NONE
    };

    app.key(KeyEvent::new(code, modifiers));
}

fn screen(app: &mut App) -> String {
    let mut terminal = ratatui::Terminal::new(TestBackend::new(140, 50)).unwrap();

    terminal.draw(|frame| app.draw(frame)).unwrap();
    let buffer = terminal.backend().buffer().clone();

    (0..50)
        .map(|y| {
            (0..140)
                .map(|x| buffer[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn compose_on_agents() -> App {
    let mut app = app_with(None);

    app.sequence_selection.sequence_lib = crate::engine::sequences::Library::load(None);
    app.sequence_selection.sequence_default = None;
    app.compose.screen = Screen::Compose;
    app.tabs_focus = false;
    app.compose.field = Field::Agents;
    let _ = screen(&mut app);

    assert!(app.compose.sidebar.shown(), "the sidebar shows at 140 columns");

    app
}

/// shift+→ on a sidebar agent: its next sequence picked at once, its steps below the card; ← back to 0 sequence.
#[test]
fn shift_right_and_left_switch_the_sequence_of_the_highlighted_agent() {
    let mut app = compose_on_agents();
    let agent = app.agent_list.agents[0].name.clone();
    let first = app.sequence_selection.sequence_lib.sequences[0].clone();

    press(&mut app, KeyCode::Right);
    let drawn = screen(&mut app);

    assert_eq!(app.sequence_of(&agent).0, first.slug);
    assert!(drawn.contains(&format!("sequence: {}", first.name)), "{drawn}");

    let steps = crate::engine::sequences::resolve(&first, &app.sequence_selection.sequence_lib);

    assert!(drawn.contains(&steps[0].title), "{drawn}");

    press(&mut app, KeyCode::Left);

    assert_eq!(app.sequence_of(&agent).0, "");

    press(&mut app, KeyCode::Left);

    let last = app
        .sequence_selection
        .sequence_lib
        .sequences
        .last()
        .unwrap()
        .slug
        .clone();

    assert_eq!(app.sequence_of(&agent).0, last, "← past no sequence wraps to the last");
}

/// Enter / tab close the steps and keep the sequence; enter keeps the field, tab moves the focus on.
#[test]
fn enter_and_tab_close_the_steps_and_keep_the_sequence() {
    let mut app = compose_on_agents();
    let agent = app.agent_list.agents[0].name.clone();

    for code in [KeyCode::Enter, KeyCode::Tab] {
        press(&mut app, KeyCode::Right);
        let picked = app.sequence_of(&agent).0;

        press(&mut app, code);

        assert!(app.sequence_selection.sequence_switch.is_none());
        assert_eq!(app.sequence_of(&agent).0, picked);
        assert_eq!(app.compose.field == Field::Agents, code == KeyCode::Enter);
        assert!(!screen(&mut app).contains("←→ sequence"));
    }
}
