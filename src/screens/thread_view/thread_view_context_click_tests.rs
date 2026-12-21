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

/// An agent that waits for its limit: the prompt's menu offers to keep it from going on.
#[test]
fn the_prompt_menu_offers_do_not_resume_while_an_agent_waits_for_its_limit() {
    let mut view = view();

    view.agents.members = vec!["ada".into()];
    view.thread.push(&crate::engine::store::Event {
        ts: 1,
        agent: Some("ada".into()),
        kind: crate::engine::store::Kind::Resume {
            at: 4_000_000_000_000,
            state: String::new(),
            sub: String::new(),
        },
    });
    view.prompt.input.set_text("a draft stays");
    screen(&mut view);
    let input = view.layout.input_rect;

    right_click(&mut view, input);
    let menu = view.ctx.as_ref().expect("a menu");
    let labels: Vec<String> = menu.items.iter().map(|item| item.label.clone()).collect();

    assert!(
        labels.contains(&"@ada: do not resume after its limit".to_string()),
        "{labels:?}"
    );
}
