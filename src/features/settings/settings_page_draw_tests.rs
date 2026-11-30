use ratatui::crossterm::event::KeyCode;

use super::*;
use crate::features::settings::settings_fixture_tests::{form, form_screen, on, press, row_of};

#[test]
fn the_entries_show_1_per_row_with_an_add_row() {
    let (directory, mut form) = form("page-listing");

    on(&mut form, "aliases");
    form.key(press(KeyCode::Enter));

    let rows = form_screen(&mut form, 100, 30);
    let docs = usize::from(row_of(&rows, "docs"));

    assert_eq!(rows[0].trim(), "path aliases · 1 alias");
    assert!(rows[docs].contains("→ ~/docs/"));
    assert_eq!(rows[docs + 1].trim(), "+ add alias");
    assert!(rows.iter().any(|row| row.contains("Short names for directories")));

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn an_armed_delete_names_its_2nd_key() {
    let (directory, mut form) = form("page-armed");

    on(&mut form, "aliases");
    form.key(press(KeyCode::Enter));
    form.key(press(KeyCode::Char('d')));

    let rows = form_screen(&mut form, 100, 30);

    assert!(rows[usize::from(row_of(&rows, "docs"))].contains("d again: delete"));

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn a_new_entry_shows_its_inputs_in_the_add_row() {
    let (directory, mut form) = form("page-input");

    form.add_alias();
    form.paste("work");

    let rows = form_screen(&mut form, 100, 30);
    let input = &rows[usize::from(row_of(&rows, "work"))];

    assert!(input.contains("→ ~/a/directory/"));
    assert!(!rows.iter().any(|row| row.contains("+ add alias")));

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn a_list_names_what_holds_with_0_entries() {
    let (directory, mut form) = form("page-always");

    on(&mut form, "sandbox_deny");
    form.key(press(KeyCode::Enter));

    let rows = form_screen(&mut form, 100, 30);

    assert_eq!(rows[0].trim(), "hidden · 0 paths");
    assert!(
        rows.iter()
            .any(|row| row.contains("always: ~/.ssh, ~/.aws, ~/.config/gh"))
    );
    assert!(rows.iter().any(|row| row.trim() == "+ add path"));

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn the_options_show_what_each_does() {
    let (directory, mut form) = form("page-options");

    on(&mut form, "sandbox");
    form.key(press(KeyCode::Enter));

    let rows = form_screen(&mut form, 100, 30);

    assert_eq!(rows[0].trim(), "sandbox · pick 1");
    assert!(
        rows.iter()
            .any(|row| row.contains("ssh:") && row.contains("its ssh host"))
    );
    assert!(rows.iter().any(|row| row.contains("off") && row.contains("0 sandbox")));

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn the_window_keeps_the_cursor_in_view() {
    assert_eq!(window(0, 10, 4), 0..4);
    assert_eq!(window(9, 10, 4), 6..10);
    assert_eq!(window(2, 3, 8), 0..3);
    assert!(window(5, 10, 4).contains(&5));
}
