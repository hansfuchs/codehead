use ratatui::crossterm::event::KeyCode;

use super::*;
use crate::features::settings::settings_fixture_tests::{click, press, row_of, screen, settings};

#[test]
fn the_rail_lists_every_section_in_1_level() {
    let (directory, settings) = settings("rail-entries");

    let entries = settings.entries();
    let labels: Vec<&str> = entries.iter().map(|entry| entry.label.as_str()).collect();

    assert_eq!(
        labels,
        [
            "+ new space",
            "paths",
            "new threads",
            "thread view",
            "side jobs",
            "sandbox",
            "sandbox paths",
            "keys",
            "colors",
            "agents",
            "harnesses",
            "mcp servers",
            "shortcuts",
            "sequences",
            "trackers"
        ]
    );

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn up_and_down_open_a_section_at_once() {
    let (directory, mut settings) = settings("rail-keys");

    settings.rail = true;

    settings.key(press(KeyCode::Up));

    assert_eq!(settings.sub, Sub::Spaces, "the spaces come 1st");

    let top = settings.key(press(KeyCode::Up));

    settings.key(press(KeyCode::Down));
    settings.key(press(KeyCode::Down));
    settings.key(press(KeyCode::Char('j')));

    assert_eq!(top, Action::Header);
    assert_eq!(settings.form.section, 2);
    assert_eq!(settings.form.specs[settings.form.focus].key, "messages");

    settings.key(press(KeyCode::Char('k')));

    assert_eq!(settings.entry(), 2);

    for _ in 0..8 {
        settings.key(press(KeyCode::Down));
    }

    assert_eq!(settings.sub, Sub::Harnesses);
    assert!(settings.rail);

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn right_hands_the_keys_to_the_rows() {
    let (directory, mut settings) = settings("rail-in");

    settings.rail = true;
    settings.key(press(KeyCode::Down));
    settings.key(press(KeyCode::Right));

    assert!(!settings.rail);
    assert!(!settings.has_keys());

    settings.key(press(KeyCode::Down));

    assert_eq!(settings.form.specs[settings.form.focus].key, "prefix");

    // ← from the rows: the rail again
    settings.key(press(KeyCode::Left));

    assert!(settings.rail);
    assert_eq!(settings.form.section, 1);

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn a_click_on_the_rail_opens_its_section() {
    let (directory, mut settings) = settings("rail-click");
    let rows = screen(&mut settings, 100, 30);

    settings.mouse(click(3, row_of(&rows, "  thread view")));

    assert_eq!(settings.form.section, 2);
    assert!(!settings.rail);

    // a title of a group: 0 section
    settings.mouse(click(3, row_of(&rows, " agents")));

    assert_eq!(settings.form.section, 2);
    assert_eq!(settings.sub, Sub::Codehead);

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn the_rail_shows_group_titles_in_lower_case() {
    let (directory, mut settings) = settings("rail-draw");

    let rows = screen(&mut settings, 100, 30);

    assert!(rows[0].starts_with(" spaces"));
    assert!(rows[1].starts_with("  + new space"));
    assert!(rows[2].starts_with(" codehead"));
    assert!(rows[3].starts_with("  paths"));
    assert!(rows.iter().any(|row| row.starts_with(" agents")));
    assert!(rows.iter().any(|row| row.starts_with(" repo")));
    assert!(rows.iter().any(|row| row.starts_with("  trackers")));

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn a_short_rail_scrolls_to_the_open_section() {
    let (directory, mut settings) = settings("rail-scroll");

    settings.switch(Sub::Harnesses);

    let rows = screen(&mut settings, 100, 8);

    assert!(rows.iter().any(|row| row.starts_with("  harnesses")));
    assert!(!rows.iter().any(|row| row.starts_with("  paths")));

    let _ = std::fs::remove_dir_all(directory);
}
