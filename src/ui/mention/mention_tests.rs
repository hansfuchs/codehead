use super::*;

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
        skip_model: None,
        space: None,
    }
}

fn key(mention: &mut Mention, input: &mut TextArea, agents: &[Agent], code: KeyCode) -> bool {
    mention.key(KeyEvent::new(code, KeyModifiers::NONE), input, agents)
}

fn screen(mention: &mut Mention, input: &mut TextArea, agents: &[Agent]) -> String {
    sized_screen(mention, input, agents, (70, 30))
}

/// The screen of WIDTH x HEIGHT, the prompt on its 2nd last row.
fn sized_screen(mention: &mut Mention, input: &mut TextArea, agents: &[Agent], (width, height): (u16, u16)) -> String {
    let prompt = Rect::new(2, height - 2, width - 4, 1);
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();

    term.draw(|frame| {
        input.render(frame, prompt, true);
        mention.render(frame, input, agents, frame.area(), prompt);
    })
    .unwrap();

    let buf = term.backend().buffer().clone();
    let text = (0..height)
        .map(|y| (0..width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");

    if std::env::var_os("SHOW").is_some() {
        eprintln!("{text}");
    }

    text
}

#[test]
fn cards_grouped_by_harness_filter_and_insert() {
    let agents = [
        agent("nova", "codex"),
        agent("amon", "claude"),
        agent("ramona", "claude"),
    ];

    assert_eq!(order(&visible(&agents, "mo")), [1, 2]);
    assert_eq!(order(&visible(&agents, "n")), [0]);
    assert_eq!(order(&visible(&agents, "")), [1, 2, 0]);

    let mut input = TextArea::new(false, "");

    input.set_text("ask @");
    input.move_end();
    let mut mention = Mention::default();

    assert!(mention.is_open(&input, &agents));

    let shown = screen(&mut mention, &mut input, &agents);

    assert!(
        shown.contains("claude · 2")
            && shown.contains("codex · 1")
            && shown.contains("amon")
            && shown.contains("claude"),
        "{shown}"
    );

    // claude: amon, ramona; codex: nova
    assert!(key(&mut mention, &mut input, &agents, KeyCode::Down));
    assert!(key(&mut mention, &mut input, &agents, KeyCode::Down));
    assert!(key(&mut mention, &mut input, &agents, KeyCode::Tab));
    assert_eq!(input.text(), "ask @nova ");
    assert_eq!(mention.picked.take(), Some(("nova".into(), None)));
    assert!(!mention.is_open(&input, &agents));

    // ↓ previews `@ramona` in the text: a draw keeps every card, enter picks ramona
    input.set_text("ask @");
    input.move_end();

    assert!(key(&mut mention, &mut input, &agents, KeyCode::Down));

    let shown = screen(&mut mention, &mut input, &agents);

    assert!(shown.contains("nova") && shown.contains("amon"), "{shown}");
    assert!(key(&mut mention, &mut input, &agents, KeyCode::Enter));
    assert_eq!(input.text(), "ask @ramona ");

    // 0 matches: closed, keys pass
    input.insert("@zz");

    assert!(!key(&mut mention, &mut input, &agents, KeyCode::Enter));
}

#[test]
fn esc_closes_until_the_at_is_gone() {
    let agents = [agent("amon", "claude")];
    let mut input = TextArea::new(false, "");
    let mut mention = Mention::default();

    input.set_text("@");
    input.move_end();

    assert!(key(&mut mention, &mut input, &agents, KeyCode::Esc));
    assert!(!mention.is_open(&input, &agents));

    // ⌫ deletes the `@`, a new `@` at the same place opens again
    assert!(!key(&mut mention, &mut input, &agents, KeyCode::Backspace));

    input.key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));

    assert!(!key(&mut mention, &mut input, &agents, KeyCode::Char('@')));

    input.insert("@");

    assert!(mention.is_open(&input, &agents));
    assert!(screen(&mut mention, &mut input, &agents).contains("amon"));
}

#[test]
fn right_opens_replace_enter_picks_left_goes_back() {
    let agents = [
        agent("amon", "claude"),
        agent("lilith", "claude"),
        agent("nova", "codex"),
    ];
    let mut input = TextArea::new(false, "");
    let mut mention = Mention {
        replaceable: vec!["amon".into(), "lilith".into()],
        ..Default::default()
    };

    input.set_text("x @no");
    input.move_end();

    assert!(key(&mut mention, &mut input, &agents, KeyCode::Right));

    let shown = screen(&mut mention, &mut input, &agents);

    assert!(
        shown.contains("nova replaces")
            && shown.contains("@amon")
            && shown.contains("@lilith")
            && shown.contains("replace"),
        "{shown}"
    );

    // ← back to add, → again, ↓ lilith, enter
    assert!(key(&mut mention, &mut input, &agents, KeyCode::Left));
    assert!(!screen(&mut mention, &mut input, &agents).contains("nova replaces"));
    assert!(key(&mut mention, &mut input, &agents, KeyCode::Right));
    assert!(key(&mut mention, &mut input, &agents, KeyCode::Down));
    assert!(key(&mut mention, &mut input, &agents, KeyCode::Enter));
    assert_eq!(input.text(), "x @nova (replaces @lilith) ");
    assert_eq!(mention.picked.take(), Some(("nova".into(), Some("lilith".into()))));
    assert!(!mention.is_open(&input, &agents));

    // amon can replace only lilith; the only agent of a thread: add only, ←→ pass
    mention.replaceable = vec!["amon".into()];
    input.set_text("x @am");
    input.move_end();

    assert!(!key(&mut mention, &mut input, &agents, KeyCode::Right));
}

#[test]
fn replace_notes_strip() {
    assert_eq!(strip_replaces("@nova (replaces @amon) go on"), "@nova go on");
    assert_eq!(strip_replaces("a (replaces @x y) b"), "a (replaces @x y) b");
    assert_eq!(strip_replaces("plain"), "plain");
}

#[test]
fn narrow_screen_replace_takes_the_place_of_the_cards() {
    let agents = [agent("amon", "claude"), agent("nova", "codex")];
    let mut input = TextArea::new(false, "");
    let mut mention = Mention {
        replaceable: vec!["amon".into()],
        ..Default::default()
    };

    input.set_text("@no");
    input.move_end();
    key(&mut mention, &mut input, &agents, KeyCode::Right);

    let shown = sized_screen(&mut mention, &mut input, &agents, (30, 10));

    assert!(shown.contains("nova replaces") && shown.contains("@amon"), "{shown}");
    assert!(key(&mut mention, &mut input, &agents, KeyCode::Enter));
    assert_eq!(input.text(), "@nova (replaces @amon) ");
}
