use super::super::start_screen_tests::{dump, key, test_app};
use super::*;
use ratatui::crossterm::event::KeyModifiers;

/// The drafts row's files button: the task's attachments with a preview; enter on one: its path into
/// the prompt, back to the task. Esc: back too.
#[test]
fn the_files_tab_shows_the_attachments_and_puts_a_path_into_the_prompt() {
    let dir = std::env::temp_dir().join(format!("codehead-compose-files-{}", crate::engine::new_id()));
    let file = dir.join("pasted-text-1.txt");

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&file, "the long paste\nline 2\n").unwrap();
    let mut app = test_app();

    app.compose
        .files
        .push(("[Pasted text #1 +2 lines]".into(), file.clone()));
    app.compose.field = Field::Drafts;
    app.draft_selection.draft_btn = 2;

    let screen = dump(&mut app, 120, 30);

    assert!(screen.contains(" files (1) "), "{screen}");

    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let screen = dump(&mut app, 120, 30);

    assert!(app.compose_files_open());
    assert!(screen.contains("pasted-text-1.txt"), "{screen}");
    assert!(screen.contains("the long paste"), "{screen}");

    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);

    assert!(!app.compose_files_open() && app.compose.field == Field::Prompt);
    assert!(
        app.compose.prompt.text().contains("pasted-text-1.txt"),
        "{}",
        app.compose.prompt.text()
    );

    app.open_compose_files();
    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);

    assert!(!app.compose_files_open() && app.outcome.is_none());

    let _ = std::fs::remove_dir_all(&dir);
}

/// A wide screen: a click on a file of the idle files pane previews it below the list; the keys
/// stay on the task (0 files tab opened).
#[test]
fn a_click_on_a_side_pane_file_previews_it_below_the_list_and_keeps_the_keys() {
    let dir = std::env::temp_dir().join(format!("codehead-compose-side-{}", crate::engine::new_id()));
    let first = dir.join("pasted-text-1.txt");
    let second = dir.join("pasted-text-2.txt");

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&first, "the first paste\n").unwrap();
    std::fs::write(&second, "the second paste\n").unwrap();
    let mut app = test_app();

    app.compose.files.push(("[Pasted text #1]".into(), first));
    app.compose.files.push(("[Pasted text #2]".into(), second));
    app.compose.field = Field::Prompt;

    let screen = dump(&mut app, 260, 50);
    let pane = app.preview.regions.attachments_area;
    let row = screen
        .lines()
        .position(|line| line.contains("pasted-text-2.txt"))
        .expect(&screen);

    app.mouse(MouseEvent {
        kind: ratatui::crossterm::event::MouseEventKind::Down(ratatui::crossterm::event::MouseButton::Left),
        column: pane.x + 3,
        row: row as u16,
        modifiers: KeyModifiers::NONE,
    });
    let screen = dump(&mut app, 260, 50);

    assert!(!app.compose_files_open() && app.compose.field == Field::Prompt);

    let preview = screen
        .lines()
        .position(|line| line.contains("the second paste"))
        .expect(&screen);

    assert!(preview > usize::from(pane.y + pane.height / 2), "{screen}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// A wide screen, the files pane holds the keys: a click into the prompt gives the keys to the
/// prompt (0 esc first).
#[test]
fn a_click_into_the_prompt_takes_the_keys_from_the_open_files_pane() {
    let mut app = test_app();

    app.compose.field = Field::Drafts;
    let _ = dump(&mut app, 260, 50);

    app.open_compose_files();
    let _ = dump(&mut app, 260, 50);
    let prompt = app.compose.prompt.area();

    app.mouse(MouseEvent {
        kind: ratatui::crossterm::event::MouseEventKind::Down(ratatui::crossterm::event::MouseButton::Left),
        column: prompt.x + 1,
        row: prompt.y,
        modifiers: KeyModifiers::NONE,
    });
    key(&mut app, KeyCode::Char('x'), KeyModifiers::NONE);

    assert!(!app.compose_files_open() && app.compose.field == Field::Prompt);
    assert!(app.compose.prompt.text().contains('x'), "{}", app.compose.prompt.text());
}
