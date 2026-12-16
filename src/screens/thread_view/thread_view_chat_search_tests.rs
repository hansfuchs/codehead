use super::*;
use ratatui::backend::TestBackend;

fn view(id: &str) -> View {
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new(id, Path::new("/tmp"), "t", tx);

    for i in 0..40u64 {
        let text = if i % 10 == 3 {
            format!("message {i}: the needle is here")
        } else {
            format!("message {i}: filler text")
        };

        view.thread.push(&store::Event {
            ts: i + 1,
            agent: Some("ada".into()),
            kind: store::Kind::Text { text },
        });
    }

    view.stream.dirty = true;
    view
}

fn key(view: &mut View, code: KeyCode, modifiers: KeyModifiers) {
    view.key(KeyEvent::new(code, modifiers));
}

fn typed(view: &mut View, text: &str) {
    for character in text.chars() {
        key(view, KeyCode::Char(character), KeyModifiers::NONE);
    }
}

/// The query row of the search bar: right above its agent row.
fn bar_row(text: &[String]) -> Option<usize> {
    text.iter()
        .position(|line| line.starts_with("agent ") && line.contains(" all "))?
        .checked_sub(1)
}

fn screen(view: &mut View) -> Vec<String> {
    let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();

    term.draw(|frame| view.draw(frame)).unwrap();
    let buf = term.backend().buffer().clone();

    (0..30)
        .map(|y| (0..100).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>())
        .collect()
}

#[test]
fn ctrl_f_searches_the_chat_enter_cycles_esc_closes_the_draft_stays() {
    let mut view = view("chatsearch-0000");

    typed(&mut view, "draft");
    screen(&mut view);
    key(&mut view, KeyCode::Char('f'), KeyModifiers::CONTROL);

    assert!(view.find.open && view.find.focus);

    typed(&mut view, "needle");

    assert_eq!(
        view.prompt.input.text(),
        "draft",
        "the query goes to the bar, not to the prompt"
    );

    let text = screen(&mut view);
    let bar = bar_row(&text).unwrap_or_else(|| panic!("{text:#?}"));

    println!("--- chat search\n{}", text.join("\n"));

    assert!(
        text[bar].contains("needle") && text[bar].contains("4/4"),
        "{}",
        text[bar]
    );

    assert!(
        text.iter().any(|line| line.contains("message 33: the needle")),
        "the newest match in view: {text:#?}"
    );

    // enter: the next older match, scrolled into view with the marker
    key(&mut view, KeyCode::Enter, KeyModifiers::NONE);
    let text = screen(&mut view);

    assert!(
        text.iter().any(|line| line.contains("message 23: the needle")),
        "{text:#?}"
    );
    assert!(text.iter().any(|line| line.contains("3/4")), "{text:#?}");
    assert!(
        text.iter()
            .any(|line| line.starts_with('▌') && line.contains("message 23")),
        "the marker: {text:#?}"
    );

    // shift+enter: newer again; wraps past the newest to the oldest
    key(&mut view, KeyCode::Enter, KeyModifiers::SHIFT);
    key(&mut view, KeyCode::Enter, KeyModifiers::SHIFT);
    let text = screen(&mut view);

    assert!(
        text.iter().any(|line| line.contains("1/4")) && text.iter().any(|line| line.contains("message 3: the needle")),
        "{text:#?}"
    );

    // esc: the bar goes, the stream stays, the keys go to the prompt
    let back = view.stream.back;

    key(&mut view, KeyCode::Esc, KeyModifiers::NONE);

    assert!(!view.find.open && view.stream.back == back);

    let text = screen(&mut view);

    assert!(bar_row(&text).is_none(), "{text:#?}");

    typed(&mut view, "!");

    assert_eq!(view.prompt.input.text(), "draft!");
}

#[test]
fn the_footer_shows_the_mode_as_a_badge() {
    let mut view = view("chatsearch-0003");
    let last = |text: &[String]| text.last().cloned().unwrap_or_default();

    assert!(!last(&screen(&mut view)).contains(" SHELL "));

    typed(&mut view, "!ls");
    let text = screen(&mut view);

    assert!(last(&text).trim_start().starts_with("SHELL"), "{}", last(&text));

    view.prompt.input.set_text("");
    key(&mut view, KeyCode::Char('f'), KeyModifiers::CONTROL);
    let text = screen(&mut view);

    assert!(last(&text).trim_start().starts_with("SEARCH"), "{}", last(&text));

    key(&mut view, KeyCode::Esc, KeyModifiers::NONE);

    assert!(!last(&screen(&mut view)).contains("SEARCH"));
}

#[test]
fn a_query_with_0_matches_says_so_and_keeps_the_stream() {
    let mut view = view("chatsearch-0001");

    screen(&mut view);
    key(&mut view, KeyCode::Char('f'), KeyModifiers::CONTROL);
    typed(&mut view, "zzqq");
    let text = screen(&mut view);

    assert!(text.iter().any(|line| line.contains("0 matches")), "{text:#?}");
    assert_eq!(view.stream.back, 0);
}

#[test]
fn ctrl_f_in_another_view_is_its_filter_not_the_chat_search() {
    let mut view = view("chatsearch-0002");

    key(&mut view, KeyCode::F(5), KeyModifiers::NONE);

    assert_eq!(view.panes.pane, Pane::Files);

    key(&mut view, KeyCode::Char('f'), KeyModifiers::CONTROL);

    assert!(view.panes.files.typing() && !view.find.open);
}

#[test]
fn the_bar_sits_right_below_the_chat_with_the_agent_row() {
    let mut view = view("chatsearch-0004");

    screen(&mut view);
    key(&mut view, KeyCode::Char('f'), KeyModifiers::CONTROL);
    let text = screen(&mut view);
    let bar = bar_row(&text).unwrap_or_else(|| panic!("{text:#?}"));

    assert!(
        text[bar].starts_with("› ") && text[bar + 1].contains(" ada "),
        "the agent row below the query: {}",
        text[bar + 1]
    );

    let label = text.iter().position(|line| line.trim() == "prompt");

    assert!(
        label.is_some_and(|label| bar + 1 < label),
        "the bar right below the chat, above the prompt's rows: {text:#?}"
    );
}

#[test]
fn a_picked_agent_hides_the_other_messages() {
    let mut view = view("chatsearch-0005");

    view.thread.push(&store::Event {
        ts: 100,
        agent: Some("zed".into()),
        kind: store::Kind::Text {
            text: "zed says hi".into(),
        },
    });
    screen(&mut view);
    key(&mut view, KeyCode::Char('f'), KeyModifiers::CONTROL);
    key(&mut view, KeyCode::Down, KeyModifiers::NONE);

    // all → ada → zed
    key(&mut view, KeyCode::Right, KeyModifiers::NONE);
    key(&mut view, KeyCode::Right, KeyModifiers::NONE);
    let text = screen(&mut view);

    assert!(text.iter().any(|line| line.contains("zed says hi")), "{text:#?}");
    assert!(
        !text.iter().any(|line| line.contains("filler text")),
        "ada's messages hide: {text:#?}"
    );

    key(&mut view, KeyCode::Esc, KeyModifiers::NONE);
    let text = screen(&mut view);

    assert!(
        text.iter().any(|line| line.contains("filler text")),
        "esc: all back: {text:#?}"
    );
}

#[test]
fn ctrl_f_with_the_sidebar_keys_toggles_its_filter_not_the_chat_search() {
    let mut view = view("chatsearch-0007");

    view.sidebar.list = Some(crate::features::thread_list::ThreadList::new(
        crate::features::thread_list::Mode::Switch,
        Some("chatsearch-0007".into()),
        None,
        Vec::new(),
    ));
    view.sidebar.keys = true;
    key(&mut view, KeyCode::Char('f'), KeyModifiers::CONTROL);

    let filtering = |view: &View| view.sidebar.list.as_ref().is_some_and(|list| list.filtering);

    assert!(filtering(&view) && !view.find.open);

    key(&mut view, KeyCode::Char('f'), KeyModifiers::CONTROL);

    assert!(!filtering(&view) && !view.find.open && view.sidebar.keys);
}

fn click(view: &mut View, column: u16, row: u16) {
    view.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    });
}

#[test]
fn a_click_on_the_find_bar_takes_the_keys_back_from_the_prompt() {
    let mut view = view("find-click");

    view.prompt.input.set_text("a draft");
    key(&mut view, KeyCode::Char('f'), KeyModifiers::CONTROL);
    typed(&mut view, "needle");

    let text = screen(&mut view);
    let bar = bar_row(&text).unwrap();
    let start = text[bar].split("needle").next().unwrap().chars().count() as u16;
    let prompt = view.prompt.input.area();

    click(&mut view, prompt.x, prompt.y);

    assert!(!view.find.focus, "a click on the prompt takes the keys");

    click(&mut view, start, bar as u16);
    typed(&mut view, "x");

    assert!(view.find.focus);
    assert_eq!(view.prompt.input.text(), "a draft");

    let row = screen(&mut view).swap_remove(bar);

    assert!(row.contains("xneedle"), "{row}");
}
