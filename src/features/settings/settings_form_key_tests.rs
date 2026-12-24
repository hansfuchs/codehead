use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::features::settings::settings_fixture_tests::{ctrl, form, on, press, saved, text};

#[test]
fn the_rows_take_the_focus_in_order() {
    let (directory, mut form) = form("rows");

    let top = form.key(press(KeyCode::Up));

    form.key(press(KeyCode::Down));
    form.key(press(KeyCode::Char('j')));

    assert_eq!(top, Action::Header);
    assert_eq!(form.specs[form.focus].key, "home");

    form.key(press(KeyCode::PageDown));

    // the end of the section, never the next
    assert_eq!(form.specs[form.focus].key, "aliases");
    assert_eq!(form.key(press(KeyCode::Char('k'))), Action::None);
    assert_eq!(form.key(press(KeyCode::Left)), Action::Header);

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn enter_opens_the_value_in_its_row() {
    let (directory, mut form) = form("edit");
    let notes = on(&mut form, "notes");

    form.key(press(KeyCode::Enter));

    assert_eq!(form.edit.as_ref().map(TextArea::text).as_deref(), Some("~/notes"));
    assert!(form.typing());

    // letters are text: m is 0 command here
    form.paste("2");
    form.key(press(KeyCode::Esc));

    assert_eq!(form.values[notes], "~/notes");
    assert!(!form.changed_only);

    form.key(press(KeyCode::Enter));
    form.paste("2");
    form.key(press(KeyCode::Enter));

    assert_eq!(form.values[notes], "~/notes2");
    assert!(form.edit.is_none());
    assert!(saved(&directory).contains("~/notes2"));

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn an_invalid_text_keeps_its_input() {
    let (directory, mut form) = form("edit-invalid");
    let accent = on(&mut form, "colors.accent");

    form.key(press(KeyCode::Enter));
    text(&mut form, "red");
    form.key(press(KeyCode::Enter));

    assert!(form.edit.is_some());
    assert!(form.error);
    assert_eq!(form.values[accent], "");

    form.key(press(KeyCode::Esc));
    form.key(press(KeyCode::Enter));
    text(&mut form, "#ff0000");
    form.key(press(KeyCode::Enter));

    assert_eq!(form.values[accent], "#ff0000");

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn a_key_setting_takes_the_pressed_key() {
    let (directory, mut form) = form("chord");
    let menu = on(&mut form, "keys.sidebar");

    form.key(press(KeyCode::Enter));
    form.key(press(KeyCode::F(8)));

    assert_eq!(form.edit.as_ref().map(TextArea::text).as_deref(), Some("F8"));

    form.key(ctrl('l'));
    form.key(press(KeyCode::Enter));

    assert_eq!(form.values[menu], "ctrl+l");
    assert_eq!(
        chord(&KeyEvent::new(KeyCode::Char('M'), KeyModifiers::ALT)).as_deref(),
        Some("alt+m")
    );
    assert_eq!(chord(&press(KeyCode::Char('x'))), None);

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn ctrl_d_sets_the_default_again() {
    let (directory, mut form) = form("clear");
    let notes = on(&mut form, "notes");

    form.key(ctrl('d'));

    assert_eq!(form.values[notes], "");
    assert_eq!(form.status, "notes: default");

    // a list: its entries go 1 by 1, never all with 1 key
    let aliases = on(&mut form, "aliases");

    form.key(ctrl('d'));

    assert_eq!(form.values[aliases], "docs=~/docs/");

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn m_shows_the_changed_settings_only() {
    let (directory, mut form) = form("changed");

    on(&mut form, "messages");
    form.key(press(KeyCode::Char('m')));

    assert!(form.changed_only);
    assert_eq!(form.specs[form.focus].key, "notes");

    form.key(press(KeyCode::Down));

    assert_eq!(form.specs[form.focus].key, "aliases");

    form.key(press(KeyCode::Char('m')));

    // all settings again: the section of the focused 1
    assert!(!form.changed_only);
    assert_eq!(form.specs[form.focus].key, "aliases");
    assert_eq!(form.section, 0);

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn ctrl_r_reads_the_file_again() {
    let (directory, mut form) = form("read-again");
    let notes = on(&mut form, "notes");

    std::fs::write(directory.join("codehead.toml"), "notes = '~/other'\n").unwrap();
    form.key(ctrl('r'));

    assert_eq!(form.values[notes], "~/other");
    assert!(form.take_applied().is_some());

    let _ = std::fs::remove_dir_all(directory);
}

/// ctrl+d makes a setting default: it leaves "changed only", the keys go to a row that is shown.
#[test]
fn a_reset_setting_never_keeps_the_keys_when_hidden() {
    let (directory, mut form) = form("changed-reset");

    form.key(press(KeyCode::Char('m')));

    for _ in 0..form.specs.len() {
        form.key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL));

        let visible = form.visible();

        assert!(visible.is_empty() || visible.contains(&form.focus));

        form.key(press(KeyCode::Down));
    }

    let _ = std::fs::remove_dir_all(directory);
}
