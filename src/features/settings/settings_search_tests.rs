use ratatui::crossterm::event::KeyCode;

use super::*;
use crate::features::settings::settings_fixture_tests::{click, ctrl, press, row_of, screen, settings};

fn search(settings: &mut Settings, query: &str) {
    settings.key(ctrl('f'));

    for letter in query.chars() {
        settings.key(press(KeyCode::Char(letter)));
    }
}

fn labels(settings: &Settings) -> Vec<&str> {
    let search = settings.search.as_ref().unwrap();

    search.results.iter().map(|found| found.label.as_str()).collect()
}

#[test]
fn the_typed_text_in_a_label_ranks_first() {
    let (directory, mut settings) = settings("search-rank");

    search(&mut settings, "san");

    assert_eq!(labels(&settings)[..2], ["sandbox", "access"]);
    assert!(settings.has_keys());
    assert!(settings.holds_esc());

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn enter_opens_the_setting_with_the_keys() {
    let (directory, mut settings) = settings("search-jump");

    settings.rail = true;
    search(&mut settings, "san");
    settings.key(press(KeyCode::Down));
    settings.key(press(KeyCode::Enter));

    assert!(settings.search.is_none());
    assert!(!settings.rail);
    assert_eq!(settings.sub, Sub::Codehead);
    assert_eq!(settings.form.specs[settings.form.focus].key, "sandbox_access");
    assert_eq!(settings.form.sections[settings.form.section].title, "sandbox");

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn the_search_reads_help_and_option_names_too() {
    let (directory, mut settings) = settings("search-scope");

    search(&mut settings, "folded");

    assert_eq!(labels(&settings), ["thoughts"]);

    settings.key(press(KeyCode::Esc));
    search(&mut settings, "subdomain");

    assert_eq!(labels(&settings), ["allowed hosts"]);

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn a_harness_setting_opens_the_harnesses() {
    let (directory, mut settings) = settings("search-harness");

    search(&mut settings, "subagent");

    let place = settings.search.as_ref().unwrap().results[0].place.clone();

    settings.key(press(KeyCode::Enter));

    assert_eq!(place, "harnesses · Claude Code");
    assert_eq!(settings.sub, Sub::Harnesses);
    assert_eq!(
        settings.harness.specs[settings.harness.focus].key,
        "harness.claude.subagent"
    );

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn a_section_of_the_rail_opens_by_its_name() {
    let (directory, mut settings) = settings("search-section");

    search(&mut settings, "sequences");
    settings.key(press(KeyCode::Enter));

    assert_eq!(settings.sub, Sub::Sequences);
    assert!(settings.search.is_none());

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn esc_closes_the_search_with_0_change() {
    let (directory, mut settings) = settings("search-esc");

    settings.key(press(KeyCode::Down));
    search(&mut settings, "colr");
    settings.key(press(KeyCode::Backspace));
    settings.paste("or\n");

    assert_eq!(settings.search.as_ref().unwrap().query, "color");

    settings.key(press(KeyCode::Esc));

    assert!(settings.search.as_ref().is_some_and(|search| search.query.is_empty()));

    settings.key(press(KeyCode::Esc));

    assert!(settings.search.is_none());
    assert_eq!(settings.form.specs[settings.form.focus].key, "styles");
    assert!(!settings.holds_esc());

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn the_results_show_1_per_row_with_section_and_key() {
    let (directory, mut settings) = settings("search-draw");

    search(&mut settings, "san");

    let rows = screen(&mut settings, 110, 30);
    let access = &rows[usize::from(row_of(&rows, "sandbox_access"))];

    assert!(rows[1].contains("› san") && rows[0].contains(&format!(" of {}", settings.searched())));
    assert!(access.contains("access") && access.contains("sandbox "));
    assert!(
        rows.iter()
            .any(|row| row.contains("Where the harnesses of a thread run."))
    );

    settings.mouse(click(40, row_of(&rows, "sandbox_access")));

    assert!(settings.search.is_none());
    assert_eq!(settings.form.specs[settings.form.focus].key, "sandbox_access");

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn a_query_with_0_results_says_so() {
    let (directory, mut settings) = settings("search-none");

    search(&mut settings, "qqqq");

    let rows = screen(&mut settings, 100, 20);

    settings.key(press(KeyCode::Enter));

    assert!(rows.iter().any(|row| row.contains("0 settings found")));
    assert!(settings.search.is_none());
    assert_eq!(settings.form.focus, 0);

    let _ = std::fs::remove_dir_all(directory);
}
