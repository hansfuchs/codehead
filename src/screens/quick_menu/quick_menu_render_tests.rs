use super::*;
use ratatui::crossterm::event::KeyModifiers;

fn agent(name: &str, harness: &str) -> Agent {
    Agent {
        name: name.into(),
        harness: harness.into(),
        account: None,
        model: None,
        color: None,
        mode: String::new(),
        prompt: None,
        last_seen: None,
        unsandboxed: false,
    }
}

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

/// 0 agents tab (the thread view's agents box, tab, has their actions), 0 tokens tab (the
/// tokens box, ctrl+o, has them); n starts a thread.
#[test]
fn the_menu_has_0_agents_tab_and_n_starts_a_thread() {
    let roster = vec![agent("amon", "claude"), agent("nova", "codex")];
    let mut menu = Menu::new(
        Vec::new(),
        Some("t1".into()),
        roster,
        vec![Card {
            id: "t1".into(),
            ..Default::default()
        }],
    );

    menu.tab = Tab::Quick;
    let text = screen(&mut menu);
    let bar = text.lines().find(|line| line.contains("search")).unwrap_or_default();

    assert!(
        bar.contains("quick") && !bar.contains("agents") && !bar.contains("tokens"),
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

    Menu::new(items, None, Vec::new(), Vec::new())
}

/// A hint line gives 1 row per key; a key row runs nothing (enter, its letter).
#[test]
fn key_rows_list_the_keys_of_a_hint_line_and_run_nothing() {
    let rows = Item::key_rows("!: shell mode · j k · ctrl+.: actions, ship ", "keys");
    let pairs: Vec<(&str, &str)> = rows.iter().map(|row| (row.key.as_str(), row.label.as_str())).collect();

    assert_eq!(pairs, [("!", "shell mode"), ("j k", ""), ("ctrl+.", "actions, ship")]);

    let mut menu = Menu::new(rows, None, Vec::new(), Vec::new());

    menu.show_quick();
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
fn the_quick_tab_scrolls_with_the_cursor() {
    let mut menu = long_menu();

    menu.show_quick();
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

/// ctrl+k: the quick tab, from each tab of the menu.
#[test]
fn ctrl_k_shows_the_quick_tab() {
    let mut menu = long_menu();

    menu.tab = Tab::Search;
    menu.key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));

    assert!(menu.tab == Tab::Quick && menu.level == Level::Body);
}
