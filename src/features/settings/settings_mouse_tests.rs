use ratatui::crossterm::event::{KeyCode, KeyModifiers, MouseEvent, MouseEventKind};

use crate::features::settings::settings_fixture_tests::{
    click, form, form_screen, on, press, row_of, screen, settings,
};

fn wheel(kind: MouseEventKind) -> MouseEvent {
    MouseEvent {
        kind,
        column: 30,
        row: 5,
        modifiers: KeyModifiers::NONE,
    }
}

#[test]
fn a_click_focuses_a_row_and_the_next_opens_it() {
    let (directory, mut form) = form("mouse-row");
    let rows = form_screen(&mut form, 100, 30);
    let styles = row_of(&rows, "  styles  ");

    form.mouse(click(10, styles));

    assert_eq!(form.specs[form.focus].key, "styles");
    assert!(form.edit.is_none());

    form.mouse(click(10, styles));

    assert!(form.edit.is_some());

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn a_click_on_another_row_applies_the_open_input() {
    let (directory, mut form) = form("mouse-commit");
    let rows = form_screen(&mut form, 100, 30);

    form.key(press(KeyCode::Enter));
    form.paste("2");
    form.mouse(click(10, row_of(&rows, "home repo  ")));

    assert_eq!(form.values[0], "~/notes2");
    assert!(form.edit.is_none());
    assert_eq!(form.specs[form.focus].key, "home");

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn a_click_picks_an_option() {
    let (directory, mut form) = form("mouse-option");
    let messages = on(&mut form, "messages");

    form.key(press(KeyCode::Enter));

    let rows = form_screen(&mut form, 100, 30);

    form.mouse(click(10, row_of(&rows, "a name and a bar per message")));

    assert_eq!(form.values[messages], "lines");
    assert!(form.page.is_none());

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn a_click_on_the_add_row_opens_a_new_entry() {
    let (directory, mut form) = form("mouse-add");

    on(&mut form, "aliases");
    form.key(press(KeyCode::Enter));

    let rows = form_screen(&mut form, 100, 30);

    form.mouse(click(10, row_of(&rows, "+ add alias")));

    assert!(form.typing());

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn the_wheel_moves_the_focus() {
    let (directory, mut form) = form("mouse-wheel");

    form.mouse(wheel(MouseEventKind::ScrollDown));
    form.mouse(wheel(MouseEventKind::ScrollDown));
    form.mouse(wheel(MouseEventKind::ScrollUp));

    assert_eq!(form.specs[form.focus].key, "styles");

    form.mouse(wheel(MouseEventKind::ScrollUp));
    form.mouse(wheel(MouseEventKind::ScrollUp));

    assert_eq!(form.focus, 0);

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn a_click_in_the_rows_takes_the_keys_from_the_rail() {
    let (directory, mut settings) = settings("mouse-rail");

    settings.rail = true;

    let rows = screen(&mut settings, 100, 30);

    settings.mouse(click(40, row_of(&rows, "  styles  ")));

    assert!(!settings.rail);
    assert_eq!(settings.form.specs[settings.form.focus].key, "styles");

    let _ = std::fs::remove_dir_all(directory);
}
