use ratatui::crossterm::event::KeyCode;

use super::*;
use crate::features::settings::settings_fixture_tests::{form, form_screen, on, press, row_of};

#[test]
fn a_text_wraps_at_its_words() {
    let lines = wrapped("Paths the setup script of a worktree reads in its sandbox.", 20);

    assert!(lines.len() > 2);
    assert!(lines.iter().all(|line| line.chars().count() <= 20));
    assert_eq!(
        lines.join(" "),
        "Paths the setup script of a worktree reads in its sandbox."
    );
    assert_eq!(wrapped("", 20), Vec::<String>::new());
}

#[test]
fn the_help_of_the_focused_setting_shows_in_full() {
    let (directory, mut form) = form("detail");
    let hosts = on(&mut form, "network_allow");
    let help = form.specs[hosts].help;

    let rows = form_screen(&mut form, 60, 30);
    let below: Vec<&str> = rows[usize::from(row_of(&rows, "────"))..]
        .iter()
        .map(|row| row.trim())
        .collect();

    assert!(below.join(" ").contains(help));
    assert!(
        below
            .join(" ")
            .contains("default: the harnesses' own APIs · key: network_allow")
    );
    assert!(rows.iter().all(|row| row.chars().count() <= 60));

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn a_set_value_has_a_mark_and_a_default_has_none() {
    let (directory, mut form) = form("marks");

    let rows = form_screen(&mut form, 100, 30);
    let notes = &rows[usize::from(row_of(&rows, " notes "))];
    let home = &rows[usize::from(row_of(&rows, "home repo  "))];
    let aliases = &rows[usize::from(row_of(&rows, "path aliases"))];

    assert!(notes.starts_with("▌● notes") && notes.ends_with("~/notes"));
    assert!(!home.contains('●') && home.ends_with("none"));
    assert!(aliases.contains("● path aliases") && aliases.ends_with("1 alias · docs"));
    assert!(rows[0].contains("Where codehead reads notes"));

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn the_options_of_a_choice_show_below_its_row() {
    let (directory, mut form) = form("choice-detail");

    on(&mut form, "thoughts");

    let rows = form_screen(&mut form, 100, 30);

    assert!(
        rows.iter()
            .any(|row| row.contains("hidden") && row.contains("0 thoughts in the chat"))
    );
    assert!(
        rows.iter()
            .any(|row| row.contains("open") && row.contains("every thought in full"))
    );

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn the_open_input_shows_in_its_row() {
    let (directory, mut form) = form("input-row");

    form.key(press(KeyCode::Enter));
    form.paste("-more");

    let rows = form_screen(&mut form, 100, 30);

    assert!(rows[usize::from(row_of(&rows, " notes "))].contains("~/notes-more"));
    assert_eq!(form.help()[0].0, "enter");

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn the_changed_settings_show_under_their_section() {
    let (directory, mut form) = form("changed-rows");

    form.key(press(KeyCode::Char('m')));

    let rows = form_screen(&mut form, 100, 30);

    assert!(rows.iter().any(|row| row.contains("● notes")));
    assert!(rows.iter().any(|row| row.contains("● path aliases")));
    assert!(!rows.iter().any(|row| row.contains("  styles  ")));

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn an_error_shows_in_the_last_row() {
    let (directory, mut form) = form("foot");
    let messages = on(&mut form, "messages");

    form.set(messages, "boxes");

    let rows = form_screen(&mut form, 100, 30);

    assert_eq!(rows[29].trim(), "not applied: messages: bubbles or lines, not boxes");

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn a_long_section_scrolls_to_the_focused_row() {
    let (directory, mut form) = form("scroll");

    on(&mut form, "colors.scheme");

    for _ in 0..16 {
        form.key(press(KeyCode::Down));
    }

    let label = form.specs[form.focus].label;
    let rows = form_screen(&mut form, 100, 16);

    assert!(rows.iter().any(|row| row.starts_with("▌") && row.contains(label)));

    let _ = std::fs::remove_dir_all(directory);
}
