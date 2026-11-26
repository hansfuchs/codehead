use super::super::start_screen_tests::{dump, key, test_app};
use super::*;
use ratatui::crossterm::event::KeyModifiers;

/// The drafts row's files button: the task's attachments with a preview; ⏎ on one: its path into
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
    assert!(screen.contains("[Pasted text #1] pasted-text-1.txt"), "{screen}");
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
