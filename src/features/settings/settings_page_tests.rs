use ratatui::crossterm::event::KeyCode;

use super::*;
use crate::features::settings::settings_fixture_tests::{form, on, press, saved, text};

fn listing(form: &Form) -> &Listing {
    match &form.page {
        Some(Page::Listing(listing)) => listing,
        _ => panic!("0 listing open"),
    }
}

fn options(form: &Form) -> &Options {
    match &form.page {
        Some(Page::Options(options)) => options,
        _ => panic!("0 options open"),
    }
}

#[test]
fn an_alias_gets_added_with_its_name_then_its_target() {
    let (directory, mut form) = form("alias-add");
    let aliases = on(&mut form, "aliases");

    form.key(press(KeyCode::Enter));
    form.key(press(KeyCode::Char('a')));
    text(&mut form, "work");
    form.key(press(KeyCode::Enter));
    form.paste("/srv/work/");
    form.key(press(KeyCode::Enter));

    assert_eq!(form.values[aliases], "docs=~/docs/\nwork=/srv/work/");
    assert!(listing(&form).input.is_none());
    assert_eq!(listing(&form).cursor, 1);
    assert!(saved(&directory).contains("/srv/work/"));

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn an_invalid_entry_keeps_its_input() {
    let (directory, mut form) = form("alias-invalid");
    let aliases = on(&mut form, "aliases");

    form.add_alias();
    text(&mut form, "bad name");
    form.key(press(KeyCode::Enter));
    form.paste("/srv/x/");
    form.key(press(KeyCode::Enter));

    assert!(form.error);
    assert!(listing(&form).input.is_some());
    assert_eq!(form.values[aliases], "docs=~/docs/");

    form.key(press(KeyCode::Esc));

    assert!(listing(&form).input.is_none());

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn d_twice_deletes_the_entry_under_the_cursor() {
    let (directory, mut form) = form("alias-delete");
    let aliases = on(&mut form, "aliases");

    form.key(press(KeyCode::Enter));
    form.key(press(KeyCode::Char('d')));

    assert!(listing(&form).armed);
    assert_eq!(form.values[aliases], "docs=~/docs/");

    form.key(press(KeyCode::Char('d')));

    assert_eq!(form.values[aliases], "");
    assert!(!saved(&directory).contains("docs"));

    // 0 entry under the cursor: the add row, d does nothing
    form.key(press(KeyCode::Char('d')));

    assert!(!listing(&form).armed);

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn another_key_disarms_the_delete() {
    let (directory, mut form) = form("alias-disarm");
    let aliases = on(&mut form, "aliases");

    form.key(press(KeyCode::Enter));
    form.key(press(KeyCode::Char('d')));
    form.key(press(KeyCode::Down));
    form.key(press(KeyCode::Up));
    form.key(press(KeyCode::Char('d')));

    assert!(listing(&form).armed);
    assert_eq!(form.values[aliases], "docs=~/docs/");

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn a_list_takes_each_entry_alone() {
    let (directory, mut form) = form("hosts");
    let hosts = on(&mut form, "network_allow");

    form.key(press(KeyCode::Enter));
    form.key(press(KeyCode::Enter));
    text(&mut form, "*.npmjs.org");
    form.key(press(KeyCode::Enter));
    form.key(press(KeyCode::Char('a')));
    text(&mut form, "localhost:4000");
    form.key(press(KeyCode::Enter));

    assert_eq!(form.values[hosts], "*.npmjs.org localhost:4000");

    // enter on an entry: its text opens, the changed text replaces it
    form.key(press(KeyCode::Home));
    form.key(press(KeyCode::Enter));
    form.key(press(KeyCode::Backspace));
    form.key(press(KeyCode::Enter));

    assert_eq!(form.values[hosts], "*.npmjs.or localhost:4000");
    assert!(saved(&directory).contains("*.npmjs.or localhost:4000"));

    form.key(press(KeyCode::Esc));

    assert!(form.page.is_none());

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn an_option_gets_picked_with_enter() {
    let (directory, mut form) = form("options");
    let messages = on(&mut form, "messages");

    form.key(press(KeyCode::Enter));

    // unset: the cursor on the default
    assert_eq!(options(&form).choices[options(&form).cursor].value, "bubbles");

    form.key(press(KeyCode::Down));
    form.key(press(KeyCode::Enter));

    assert_eq!(form.values[messages], "lines");
    assert!(form.page.is_none());

    form.key(press(KeyCode::Enter));

    assert_eq!(options(&form).cursor, 1);

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn an_option_with_a_typed_end_opens_an_input() {
    let (directory, mut form) = form("start");
    let sandbox = on(&mut form, "sandbox");

    form.open_page();

    let ssh = options(&form)
        .choices
        .iter()
        .position(|option| option.value == "ssh:")
        .unwrap();

    for _ in 0..ssh {
        form.key(press(KeyCode::Down));
    }

    form.key(press(KeyCode::Home));

    for _ in 0..ssh {
        form.key(press(KeyCode::Char('j')));
    }

    form.key(press(KeyCode::Enter));

    assert!(form.typing());

    text(&mut form, "box");
    form.key(press(KeyCode::Enter));

    assert_eq!(form.values[sandbox], "ssh:box");
    assert!(form.page.is_none());

    // the page opens on the start the value has, its input with the value
    form.open_page();
    form.key(press(KeyCode::Enter));

    assert_eq!(form.page.as_mut().and_then(Page::input).unwrap().text(), "ssh:box");

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn a_free_setting_takes_typed_text() {
    let (directory, mut form) = form("free");
    let editor = on(&mut form, "editor");

    form.open_page();
    form.key(press(KeyCode::End));
    form.key(press(KeyCode::Enter));
    text(&mut form, "ruth");
    form.key(press(KeyCode::Enter));

    assert_eq!(form.values[editor], "ruth");

    // a value that is 0 option: the cursor on "other"
    form.open_page();

    assert_eq!(options(&form).cursor, options(&form).choices.len());

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn space_on_a_row_takes_the_next_option() {
    let (directory, mut form) = form("cycle");
    let previews = on(&mut form, "previews");

    form.key(press(KeyCode::Char(' ')));

    assert_eq!(form.values[previews], "kitty");

    for _ in 0..4 {
        form.key(press(KeyCode::Char(' ')));
    }

    assert_eq!(form.values[previews], "auto");
    assert!(form.page.is_none());

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn the_cursor_moves_with_the_list_keys() {
    let down = press(KeyCode::Char('j'));
    let up = press(KeyCode::Char('k'));

    assert_eq!(moved(&down, 0, 3), 1);
    assert_eq!(moved(&up, 1, 3), 0);
    assert_eq!(moved(&press(KeyCode::End), 0, 3), 2);
    assert_eq!(typed_start("ssh:box", "ssh:"), "ssh:box");
    assert_eq!(typed_start("os", "ssh:"), "ssh:");
}
