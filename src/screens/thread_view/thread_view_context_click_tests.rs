use super::*;

fn view() -> View {
    let (tx, _rx) = crate::infra::bus::channel();

    View::new("ctxclick-0000", Path::new("/tmp"), "thread c", tx)
}

fn screen(view: &mut View) -> String {
    let mut term = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();

    term.draw(|frame| view.draw(frame)).unwrap();
    let buf = term.backend().buffer().clone();

    (0..30)
        .map(|y| (0..100).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn right_click(view: &mut View, at: Rect) {
    view.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Right),
        column: at.x + at.width / 2,
        row: at.y + at.height / 2,
        modifiers: KeyModifiers::NONE,
    });
}

fn title(view: &View) -> String {
    view.ctx.as_ref().map_or_else(String::new, |menu| menu.title.clone())
}

/// A right click in the prompt: the prompt's menu, as ctrl+. there.
#[test]
fn a_right_click_on_the_prompt_opens_its_context_menu() {
    let mut view = view();

    screen(&mut view);
    let input = view.layout.input_rect;

    right_click(&mut view, input);
    let text = screen(&mut view);

    assert_eq!(title(&view), "prompt", "{text}");
}

/// The changes view: a right click on the review gives it the keys, its menu opens; a right
/// click out of an open menu opens the menu of the thing there.
#[test]
fn a_right_click_on_the_changes_view_focuses_it_and_retargets_an_open_menu() {
    let mut view = view();

    view.key(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::ALT));
    view.panes.prompt_focus = true;
    screen(&mut view);
    let input = view.layout.input_rect;

    right_click(&mut view, input);
    screen(&mut view);

    assert_eq!(title(&view), "prompt");

    let area = view.layout.view_rect;

    right_click(&mut view, Rect::new(area.x + 2, area.y + 6, 1, 1));
    let text = screen(&mut view);

    assert!(view.ctx.is_some() && title(&view) != "prompt", "{text}");
    assert!(matches!(view.region(), Region::View | Region::Panel), "{text}");
}

/// A right click on a context menu's own rows: the menu stays, 0 run.
#[test]
fn a_right_click_inside_the_menu_keeps_it() {
    let mut view = view();

    screen(&mut view);
    view.open_ctx();
    screen(&mut view);
    let rows = view.ctx.as_ref().map_or(0, |menu| menu.items.len());
    let area = Rect {
        y: view.layout.input_rect.y.saturating_sub(2),
        height: 1,
        ..view.layout.input_rect
    };

    right_click(&mut view, Rect { width: 4, ..area });

    assert!(rows > 0 && view.ctx.is_some());
}

/// The screen's cells, 1 string per cell, at 140 × 40.
fn cells(view: &mut View) -> Vec<Vec<String>> {
    let mut term = Terminal::new(ratatui::backend::TestBackend::new(140, 40)).unwrap();

    term.draw(|frame| view.draw(frame)).unwrap();
    let buf = term.backend().buffer().clone();

    (0..40u16)
        .map(|y| (0..140).map(|x| buf[(x, y)].symbol().to_string()).collect())
        .collect()
}

/// A view of thread 1 of 3, the 3 cards in its sidebar.
fn sidebar_view() -> View {
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new("ctxclick-0001", Path::new("/"), "thread c", tx);

    view.agents.members = vec!["ada".into()];
    view.agents.roster = vec![crate::domain::agents::Agent {
        name: "ada".into(),
        harness: "claude".into(),
        ..Default::default()
    }];
    view.sync_order();
    let cards = (0..3)
        .map(|i| crate::ui::thread_card::Card {
            id: format!("ctxclick-000{i}"),
            title: format!("title {i}"),
            ..Default::default()
        })
        .collect();

    view.sidebar.list = Some(crate::features::thread_list::ThreadList::new(
        crate::features::thread_list::Mode::Switch,
        Some("ctxclick-0001".into()),
        None,
        cards,
    ));

    view
}

/// The cards' titles drawn on the accent highlight.
fn lit_titles(view: &mut View) -> Vec<String> {
    let mut term = Terminal::new(ratatui::backend::TestBackend::new(140, 40)).unwrap();

    term.draw(|frame| view.draw(frame)).unwrap();
    let buf = term.backend().buffer();

    (0..40u16)
        .filter_map(|y| {
            let row: String = (0..140).map(|x| buf[(x, y)].symbol()).collect();
            let x = row.find("title ")?;
            let title = row[x..x + 7].to_string();

            (buf[(x as u16, y)].bg == crate::ui::theme::pal().accent).then_some(title)
        })
        .collect()
}

/// The sidebar without the keys: only the thread in view lit, 0 cursor on another card. Tab
/// into the list: the cursor starts on the thread in view.
#[test]
fn the_sidebar_lights_the_thread_in_view_until_the_list_has_the_keys() {
    let mut view = sidebar_view();

    assert_eq!(lit_titles(&mut view), ["title 1"], "0 keys: the thread in view");

    view.key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));

    assert!(view.sidebar.keys, "tab: the keys to the list");
    assert_eq!(lit_titles(&mut view), ["title 1"], "the keys: the cursor on it");
}

/// The sidebar's thread actions: right of the sidebar, beside the card; a click off them closes
/// them.
#[test]
fn a_right_click_on_a_sidebar_thread_opens_its_actions_right_of_the_sidebar() {
    let mut view = sidebar_view();
    let before = cells(&mut view);

    let card = before
        .iter()
        .position(|row| row.concat().contains("title 2"))
        .expect("the card of title 2");

    let edge = view.sidebar.list_rect().right();

    right_click(&mut view, Rect::new(5, card as u16, 1, 1));
    let after = cells(&mut view);

    let (y, x) = after
        .iter()
        .enumerate()
        .find_map(|(y, row)| {
            (0..row.len().saturating_sub(7))
                .find(|&x| row[x..x + 7].concat() == "actions")
                .map(|x| (y, x))
        })
        .unwrap_or_else(|| panic!("0 actions: {after:#?}"));

    assert!(x as u16 > edge, "right of the sidebar: x {x}, edge {edge}");
    assert!((card - 1..=card).contains(&y), "beside the card: y {y}, card {card}");

    view.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: edge + 30,
        row: 10,
        modifiers: KeyModifiers::NONE,
    });

    assert!(
        !view.sidebar.list.as_ref().unwrap().modal(),
        "a click off them closes them"
    );

    // ctrl+. while the list has the keys: its actions, never the view's menu
    view.sidebar.keys = true;
    view.key(KeyEvent::new(KeyCode::Char('.'), KeyModifiers::CONTROL));

    assert!(view.ctx.is_none(), "0 menu of the view");
    assert!(view.sidebar.list.as_ref().unwrap().modal(), "ctrl+. opens the actions");
}

/// An open `@` dropdown of the prompt: a click in the chat closes it, as esc.
#[test]
fn a_click_off_the_mention_dropdown_closes_it() {
    let mut view = view();

    view.agents.roster = vec![crate::domain::agents::Agent {
        name: "ada".into(),
        harness: "claude".into(),
        ..Default::default()
    }];
    view.key(KeyEvent::new(KeyCode::Char('@'), KeyModifiers::NONE));
    screen(&mut view);
    let open = view.prompt_dropdown();
    let stream = view.layout.stream_rect;

    view.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: stream.x + 2,
        row: stream.y + 2,
        modifiers: KeyModifiers::NONE,
    });

    assert!(open, "@ opens the dropdown");
    assert!(!view.prompt_dropdown(), "a click off it closes it");
    assert_eq!(view.prompt.input.text(), "@", "the text stays");
}
