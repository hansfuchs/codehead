use super::*;
use ratatui::crossterm::event::KeyModifiers;

fn key_event(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn menu() -> Menu {
    Menu::new(vec![Item {
        label: "keys".into(),
        key: "?".into(),
        id: 7,
        section: "help",
    }])
}

#[test]
fn a_command_palette_below_the_header_centered_on_wide_screens() {
    let mut menu = menu();

    for (width, height) in [(240u16, 60u16), (90, 30)] {
        let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();

        terminal.draw(|frame| menu.render(frame, frame.area())).unwrap();
        let bounds = menu.layout.frame;

        assert_eq!(bounds.y, 1, "below the header row");

        let (left, right) = (bounds.x, width - bounds.right());

        assert!(left.abs_diff(right) <= 1, "centered: {bounds:?} in {width}");
        assert!(bounds.width <= 100 && bounds.width >= 76.min(width - 4), "{bounds:?}");
    }
}

#[test]
fn quick_commands_run() {
    let mut menu = menu();

    assert_eq!(menu.key(key_event(KeyCode::Enter)), Action::Home(Home::New));

    // home: the start screen as it was (h too)
    menu.key(key_event(KeyCode::Down));

    assert_eq!(menu.key(key_event(KeyCode::Enter)), Action::Back);
    assert_eq!(menu.key(key_event(KeyCode::Char('h'))), Action::Back);

    menu.key(key_event(KeyCode::Down));

    assert_eq!(menu.key(key_event(KeyCode::Enter)), Action::Home(Home::Settings));

    menu.key(key_event(KeyCode::Down));

    assert_eq!(menu.key(key_event(KeyCode::Enter)), Action::Command(7));

    // the last row: ↓ stays
    menu.key(key_event(KeyCode::Down));

    assert_eq!(menu.key(key_event(KeyCode::Enter)), Action::Command(7));
}

#[test]
fn esc_tab_and_the_quick_key_close() {
    let mut menu = menu();

    assert_eq!(menu.key(key_event(KeyCode::Esc)), Action::Close);
    assert_eq!(menu.key(key_event(KeyCode::Tab)), Action::Close);
    assert_eq!(
        menu.key(KeyEvent::new(KeyCode::Char('m'), KeyModifiers::ALT)),
        Action::Close
    );

    // the older key
    assert_eq!(
        menu.key(KeyEvent::new(KeyCode::Char('i'), KeyModifiers::CONTROL)),
        Action::Close
    );
}

#[test]
fn live_quick_items_keep_the_cursor_on_its_command() {
    let item = |label: &str, id| Item {
        label: label.into(),
        key: String::new(),
        id,
        section: "agents",
    };
    let mut menu = Menu::new(vec![item("@a: flow (0 flow)", 100), item("@b: flow (0 flow)", 103)]);

    for _ in 0..5 {
        menu.key(key_event(KeyCode::Down));
    }

    assert_eq!(menu.key(key_event(KeyCode::Enter)), Action::Command(103));

    // @a leaves, @b's sequence moves on: the cursor stays on @b's row, the label is new
    menu.set_items(vec![item("@b: flow (fix · step 2)", 103)]);

    assert_eq!(
        menu.items.last().map(|item| item.label.as_str()),
        Some("@b: flow (fix · step 2)")
    );
    assert_eq!(menu.key(key_event(KeyCode::Enter)), Action::Command(103));
}

#[test]
fn a_key_shows_only_on_the_row_it_runs() {
    let command = |label: &str, key: &str, id| Item {
        label: label.into(),
        key: key.into(),
        id,
        section: "this screen",
    };
    let mut menu = Menu::new(vec![
        command("upgrade", "u", 0),
        command("new agent", "n", 1),
        command("notifications", "u", 2),
    ]);

    let keys: Vec<&str> = menu.items.iter().skip(3).map(|item| item.key.as_str()).collect();

    assert_eq!(keys, ["u", "", ""], "`n` is the new thread's, `u` the upgrade's");
    assert_eq!(menu.key(key_event(KeyCode::Char('u'))), Action::Command(0));
    assert_eq!(menu.key(key_event(KeyCode::Char('n'))), Action::Home(Home::New));
}
