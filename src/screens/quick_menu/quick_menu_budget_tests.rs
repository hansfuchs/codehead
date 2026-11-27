//! The key budget of the menu's tasks: an hourly task 1-2 keys, a daily one max. 2 + text. Each
//! case counts its keys; a change that needs more fails here.

use super::*;
use ratatui::crossterm::event::KeyModifiers;

fn card(id: &str, title: &str) -> Card {
    Card {
        id: id.into(),
        title: title.into(),
        state: "open".into(),
        ..Default::default()
    }
}

/// The menu over thread `here`, 3 more threads; KEYS pressed (the `ctrl+p` that opened it counts
/// as 1): the last action and the key count.
fn run(keys: &[KeyEvent]) -> (Action, usize) {
    let cards = vec![
        card("here", "the thread in view"),
        card("prev", "the previous thread"),
        card("old", "deploy the webhook fix"),
        card("older", "an older thread"),
    ];
    let mut menu = Menu::new(Vec::new(), Some("here".into()), Vec::new(), cards);
    let mut last = Action::None;

    for key in keys {
        last = menu.key(*key);
    }

    (last, keys.len() + 1)
}

fn press(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

#[test]
fn the_previous_thread_takes_2_keys() {
    let (action, keys) = run(&[press(KeyCode::Enter)]);

    assert!(matches!(&action, Action::Open(card) if card.id == "prev"), "{action:?}");
    assert!(keys <= 2, "ctrl+p enter: {keys} keys");
}

#[test]
fn a_thread_by_name_takes_2_keys_and_the_text() {
    let mut keys: Vec<KeyEvent> = "webhook".chars().map(|letter| press(KeyCode::Char(letter))).collect();

    keys.push(press(KeyCode::Enter));
    let typed = "webhook".len();
    let (action, count) = run(&keys);

    assert!(matches!(&action, Action::Open(card) if card.id == "old"), "{action:?}");
    assert!(
        count - typed <= 2,
        "ctrl+p <text> enter: {} keys + the text",
        count - typed
    );
}

#[test]
fn a_new_thread_takes_3_keys() {
    let menu_key = KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL);
    let (action, keys) = run(&[menu_key, press(KeyCode::Char('n'))]);

    assert_eq!(action, Action::Home(Home::New));
    assert!(keys <= 3, "ctrl+p ctrl+p n: {keys} keys");
}
