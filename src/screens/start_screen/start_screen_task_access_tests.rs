use super::*;

use crate::domain::sandbox_access::Template;

#[test]
fn the_access_row_opens_the_panel_and_its_save_goes_into_the_new_thread() {
    let mut app = test_app();

    app.compose.screen = Screen::Compose;
    app.compose.prompt.set_text("Fix the deploy script");
    app.compose.field = Field::Access;
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let opened = app.task_access.panel.is_some();
    let drawn = dump(&mut app, 120, 40);

    key(&mut app, KeyCode::Char(' '), KeyModifiers::NONE);
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let row = dump(&mut app, 120, 40);

    assert!(opened);
    assert!(drawn.contains("sandbox access · new task"), "{drawn}");
    assert!(app.task_access.panel.is_none());

    // from the default `read`: space is the next template, `private`
    assert_eq!(app.task_access.own.template, Some(Template::Private));
    assert!(row.contains(" private "), "{row}");
    assert!(row.contains("this task's own"), "{row}");

    key(&mut app, KeyCode::Enter, KeyModifiers::CONTROL);

    match app.outcome.take() {
        Some(Outcome::New { access, .. }) => assert_eq!(access.template, Some(Template::Private)),
        _ => panic!("0 new thread"),
    }
}

#[test]
fn esc_in_the_panel_keeps_the_access_as_it_was() {
    let mut app = test_app();

    app.compose.screen = Screen::Compose;
    app.compose.field = Field::Access;
    app.open_task_access();
    key(&mut app, KeyCode::Char(' '), KeyModifiers::NONE);
    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);

    assert!(app.task_access.panel.is_none());
    assert!(app.task_access.own.is_empty());
}

#[test]
fn a_click_on_the_access_row_opens_the_panel() {
    let mut app = test_app();

    app.compose.screen = Screen::Compose;
    dump(&mut app, 120, 40);
    let row = app.preview.regions.access_row;

    app.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: row.x + 3,
        row: row.y,
        modifiers: KeyModifiers::NONE,
    });

    assert!(app.compose.field == Field::Access);
    assert!(app.task_access.panel.is_some());
}

/// 80×24 is the default terminal: each field shows while it has the keys, the start row always.
#[test]
fn a_low_form_scrolls_to_the_field_with_the_keys() {
    let mut app = test_app();

    app.compose.screen = Screen::Compose;
    app.compose.prompt.set_text("Fix the deploy script");

    for (field, shows) in [
        (Field::Prompt, "Fix the deploy script"),
        (Field::Title, " title"),
        (Field::Repo, " works in"),
        (Field::Access, " access"),
        (Field::Agents, " agents · "),
        (Field::Notes, " notes · 0 picked · enter"),
    ] {
        app.compose.field = field;
        let drawn = dump(&mut app, 80, 24);

        assert!(drawn.contains(shows), "{drawn}");
        assert!(drawn.contains(crate::ui::keys::SEND_KEY), "{drawn}");
        assert_eq!(drawn.contains("↓ more: tab"), !drawn.contains(" notes · "), "{drawn}");
    }

    assert!(!dump(&mut app, 120, 50).contains("↓ more: tab"));
}
