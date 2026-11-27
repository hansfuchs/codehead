use super::*;
use ratatui::crossterm::event::KeyModifiers;

fn agent(name: &str, harness: &str) -> Agent {
    Agent {
        name: name.into(),
        harness: harness.into(),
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
