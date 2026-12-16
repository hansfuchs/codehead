use super::*;
use ratatui::crossterm::event::KeyModifiers;

fn screen(menu: &mut Menu) -> String {
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(90, 34)).unwrap();

    terminal.draw(|frame| menu.render(frame, frame.area())).unwrap();
    let buffer = terminal.backend().buffer().clone();
    let text = (0..34)
        .map(|y| (0..90).map(|x| buffer[(x, y)].symbol().to_string()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");

    if std::env::var_os("SHOW").is_some() {
        eprintln!("{text}");
    }

    text
}

/// The modal: its title, the codehead rows, the keys; n starts a thread.
#[test]
fn the_modal_lists_the_quick_rows_and_n_starts_a_thread() {
    let mut menu = Menu::new(Vec::new());
    let text = screen(&mut menu);

    assert!(
        text.contains(" quick ") && text.contains("new thread") && text.contains("esc: close"),
        "{text}"
    );
    assert_eq!(
        menu.key(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE)),
        Action::Home(Home::New)
    );
}

fn long_menu() -> Menu {
    let mut items = Item::key_rows("!: shell mode · j k · ctrl+.: actions, ship ", "keys: prompt");

    items.extend((0..40).map(|i| Item {
        label: format!("command {i}"),
        key: String::new(),
        id: 100 + i,
        section: "thread",
    }));

    Menu::new(items)
}

/// A hint line gives 1 row per key; a key row runs nothing (enter, its letter).
#[test]
fn key_rows_list_the_keys_of_a_hint_line_and_run_nothing() {
    let rows = Item::key_rows("!: shell mode · j k · ctrl+.: actions, ship ", "keys");
    let pairs: Vec<(&str, &str)> = rows.iter().map(|row| (row.key.as_str(), row.label.as_str())).collect();

    assert_eq!(pairs, [("!", "shell mode"), ("j k", ""), ("ctrl+.", "actions, ship")]);

    let mut menu = Menu::new(rows);

    menu.qcursor = menu.items.iter().position(|item| item.key == "!").unwrap();

    assert_eq!(
        menu.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        Action::None
    );
    assert_eq!(
        menu.key(KeyEvent::new(KeyCode::Char('!'), KeyModifiers::NONE)),
        Action::None
    );
}

/// More rows than the body holds: the list follows the cursor to the last row.
#[test]
fn the_quick_list_scrolls_with_the_cursor() {
    let mut menu = long_menu();

    let top = screen(&mut menu);

    assert!(
        top.contains("more") && top.contains('↓') && !top.contains("command 39"),
        "{top}"
    );

    for _ in 0..menu.items.len() {
        menu.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    }

    let bottom = screen(&mut menu);

    assert_eq!(menu.qcursor, menu.items.len() - 1);
    assert!(bottom.contains("command 39") && bottom.contains('↑'), "{bottom}");
    assert_eq!(bottom.matches(" more").count(), 1, "{bottom}");
}
