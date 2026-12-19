use ratatui::crossterm::event::KeyCode;

use super::*;
use crate::features::settings::settings_fixture_tests::{press, screen, settings};

#[test]
fn the_top_line_names_the_search_and_the_changed_settings() {
    let (directory, mut settings) = settings("top");

    let rows = screen(&mut settings, 200, 30);

    assert!(rows[0].contains("search → settings") && rows[1].contains("› ctrl+f: search"));
    assert!(rows[0].contains("2 not default · "));
    assert!(rows[0].trim_end().ends_with("codehead.toml"));

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn a_long_left_text_never_runs_into_the_count() {
    let (directory, mut settings) = settings("top-harness");

    settings.switch(Sub::Harnesses);

    let rows = screen(&mut settings, 90, 30);

    assert!(rows[0].trim_end().ends_with("  0 not default"));

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn the_rows_start_right_of_the_rail() {
    let (directory, mut settings) = settings("content");
    let wide = Rect::new(0, 0, 100, 30);
    let narrow = Rect::new(0, 0, 70, 30);

    let rows = screen(&mut settings, 100, 30);

    assert_eq!(settings.content(wide), Rect::new(22, 2, 78, 28));
    assert_eq!(settings.content(narrow).x, 18);
    assert!(
        rows.iter()
            .any(|row| row.contains(" notes ") && row.ends_with("● ~/notes"))
    );

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn a_small_screen_draws_without_a_panic() {
    let (directory, mut settings) = settings("small");

    settings.key(press(KeyCode::Enter));

    for (width, height) in [(30, 4), (40, 6), (60, 10), (200, 60)] {
        let rows = screen(&mut settings, width, height);

        assert_eq!(rows.len(), usize::from(height));
    }

    let _ = std::fs::remove_dir_all(directory);
}
