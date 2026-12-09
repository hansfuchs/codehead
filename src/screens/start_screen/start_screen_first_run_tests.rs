use super::start_screen_tests::dump;
use super::*;
use crate::screens::start_screen::task_start::START_KEY;

fn click(app: &mut App, area: Rect) {
    app.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: area.x,
        row: area.y,
        modifiers: KeyModifiers::NONE,
    });
}

/// The first-run form: prompt, repo, the agents, the start row.
fn simple_app() -> App {
    let mut app = test_app();

    app.compose.screen = Screen::Compose;
    app.compose.simple = true;
    app.compose.field = Field::Prompt;
    app
}

#[test]
fn the_first_run_form_shows_the_prompt_works_in_agents_and_start_only() {
    let mut app = simple_app();

    let out = dump(&mut app, 100, 40);

    assert!(out.contains("what should the agent do?"), "{out}");
    assert!(out.contains("works in"), "{out}");
    assert!(out.contains(&format!("{START_KEY} start")), "{out}");
    assert!(out.contains("↓ more options"), "{out}");
    assert!(!out.contains("title") && !out.contains("save as draft"), "{out}");
    assert!(!app.fields().contains(&Field::Title));
}

#[test]
fn down_past_the_last_field_shows_the_full_form() {
    let mut app = simple_app();

    app.compose.field = *app.fields().last().unwrap();
    key(&mut app, KeyCode::Down, KeyModifiers::NONE);
    let out = dump(&mut app, 100, 40);

    assert!(!app.compose.simple);
    assert!(out.contains("title") && !out.contains("more options"), "{out}");
}

#[test]
fn a_click_on_more_options_shows_the_full_form() {
    let mut app = simple_app();

    let _ = dump(&mut app, 100, 40);
    let more = app.preview.regions.more_button;

    click(&mut app, more);

    assert!(!app.compose.simple);
}

#[test]
fn a_click_on_start_starts_like_ctrl_enter() {
    let mut app = test_app();

    app.compose.screen = Screen::Compose;
    app.compose.field = Field::Repo;
    let _ = dump(&mut app, 100, 40);
    let start = app.preview.regions.start_button;

    click(&mut app, start);

    // 0 prompt: the start asks for the task first
    assert!(app.compose.field == Field::Prompt);
    assert!(app.outcome.is_none());
}

#[test]
fn the_prompt_and_title_inputs_share_the_fields_bg_not_the_labels() {
    let mut app = test_app();

    app.compose.screen = Screen::Compose;
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 40)).unwrap();

    terminal.draw(|frame| app.draw(frame)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    let prompt = app.compose.prompt.area();
    let title = app.compose.title.area();

    for area in [prompt, title] {
        assert_eq!(buffer[(area.x, area.y)].bg, theme::section(), "{area:?}");
        assert_eq!(buffer[(area.x - 1, area.y)].bg, theme::section(), "{area:?}");
    }
}
