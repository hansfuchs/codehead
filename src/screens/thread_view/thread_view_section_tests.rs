use super::*;
use ratatui::backend::TestBackend;

const WIDTH: u16 = 60;
const HEIGHT: u16 = 30;

fn buffer(view: &mut View) -> ratatui::buffer::Buffer {
    let mut term = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();

    term.draw(|frame| view.draw(frame)).unwrap();
    term.backend().buffer().clone()
}

fn text(buf: &ratatui::buffer::Buffer) -> Vec<String> {
    (0..HEIGHT)
        .map(|y| (0..WIDTH).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>())
        .collect()
}

/// The rows with the hover bg in the chat column.
fn lit(buf: &ratatui::buffer::Buffer) -> Vec<u16> {
    (0..HEIGHT)
        .filter(|&y| (0..WIDTH).any(|x| buf[(x, y)].bg == theme::pal().surface1))
        .collect()
}

fn mouse(view: &mut View, kind: MouseEventKind, x: u16, y: u16) {
    view.mouse(MouseEvent {
        kind,
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    });
}

fn click(view: &mut View, y: u16) {
    mouse(view, MouseEventKind::Down(MouseButton::Left), 10, y);
    mouse(view, MouseEventKind::Up(MouseButton::Left), 10, y);
}

fn row_of(rows: &[String], needle: &str) -> u16 {
    rows.iter()
        .position(|row| row.contains(needle))
        .unwrap_or_else(|| panic!("{needle} not drawn: {rows:#?}")) as u16
}

fn tool(view: &mut View, id: &str, name: &str, input: serde_json::Value) {
    view.thread.push(&store::Event {
        ts: 2,
        agent: Some("ada".into()),
        kind: store::Kind::Tool {
            id: id.into(),
            name: name.into(),
            input,
        },
    });
    view.thread.push(&store::Event {
        ts: 3,
        agent: Some("ada".into()),
        kind: store::Kind::ToolResult {
            id: id.into(),
            ok: true,
            output: "done".into(),
        },
    });
}

/// A thread with 1 run of 2 calls, then the agent's answer.
fn run_view(id: &str) -> View {
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new(id, Path::new("/tmp"), "t", tx);

    view.agents.members = vec!["ada".into()];
    view.thread.push(&store::Event {
        ts: 1,
        agent: Some("ada".into()),
        kind: store::Kind::TurnStart,
    });
    tool(&mut view, "1", "Read", serde_json::json!({"file_path": "w.rs"}));
    tool(&mut view, "2", "Read", serde_json::json!({"file_path": "x.rs"}));
    view.thread.push(&store::Event {
        ts: 4,
        agent: Some("ada".into()),
        kind: store::Kind::Text {
            text: "the answer".into(),
        },
    });

    view
}

#[test]
fn the_hover_lights_the_whole_open_run_and_a_body_click_folds_it() {
    let mut view = run_view("sectiontest-0000");
    let rows = text(&buffer(&mut view));
    let head = row_of(&rows, "2 calls");

    click(&mut view, head);
    let rows = text(&buffer(&mut view));
    let head = row_of(&rows, "2 calls");
    let body = row_of(&rows, "Read x.rs");

    assert!(body > head + 1, "the run opened: {rows:#?}");

    mouse(&mut view, MouseEventKind::Moved, 10, body);
    let buf = buffer(&mut view);
    let lit_rows = lit(&buf);
    let answer = row_of(&text(&buf), "the answer");

    assert!(lit_rows.contains(&head) && lit_rows.contains(&body), "{lit_rows:?}");
    assert!((head..=body).all(|y| lit_rows.contains(&y)), "{lit_rows:?}");
    assert!(!lit_rows.contains(&answer), "the answer: 0 hover");

    click(&mut view, body);
    let rows = text(&buffer(&mut view));

    assert!(
        !rows.iter().any(|row| row.contains("Read x.rs")),
        "the run folded: {rows:#?}"
    );
}

#[test]
fn a_drag_over_an_open_run_selects_and_keeps_it_open() {
    let mut view = run_view("sectiontest-0001");
    let rows = text(&buffer(&mut view));

    click(&mut view, row_of(&rows, "2 calls"));
    let rows = text(&buffer(&mut view));
    let body = row_of(&rows, "Read x.rs");

    mouse(&mut view, MouseEventKind::Down(MouseButton::Left), 4, body);
    mouse(&mut view, MouseEventKind::Drag(MouseButton::Left), 20, body);
    mouse(&mut view, MouseEventKind::Up(MouseButton::Left), 20, body);
    let rows = text(&buffer(&mut view));

    assert!(
        rows.iter().any(|row| row.contains("Read x.rs")),
        "still open: {rows:#?}"
    );
    assert!(!crate::infra::clip::LAST.with_borrow(String::is_empty), "drag copied");
}

/// The stream's rows as drawn on a WIDTH × HEIGHT screen, the stream's 1st row first.
fn stream_at(view: &mut View, width: u16, height: u16) -> Vec<String> {
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();

    term.draw(|frame| view.draw(frame)).unwrap();

    let buf = term.backend().buffer().clone();
    let area = view.layout.stream_rect;

    (area.y..area.bottom())
        .map(|y| (area.x..area.right()).map(|x| buf[(x, y)].symbol()).collect())
        .collect()
}

/// A click on row ROW of the stream.
fn click_stream(view: &mut View, row: u16) {
    let area = view.layout.stream_rect;

    for kind in [
        MouseEventKind::Down(MouseButton::Left),
        MouseEventKind::Up(MouseButton::Left),
    ] {
        mouse(view, kind, area.x + 10, area.y + row);
    }
}

fn texts(view: &mut View, from: u64, count: u64) {
    for ts in from..from + count {
        view.thread.push(&store::Event {
            ts,
            agent: Some("ada".into()),
            kind: store::Kind::Text {
                text: format!("line {ts}"),
            },
        });
    }
}

/// A thread higher than every screen: 40 messages, 1 run of 2 calls, AFTER messages.
fn long_view(id: &str, after: u64) -> View {
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new(id, Path::new("/tmp"), "t", tx);

    view.agents.members = vec!["ada".into()];
    view.thread.push(&store::Event {
        ts: 1,
        agent: Some("ada".into()),
        kind: store::Kind::TurnStart,
    });
    texts(&mut view, 100, 40);
    tool(&mut view, "1", "Read", serde_json::json!({"file_path": "w.rs"}));
    tool(&mut view, "2", "Read", serde_json::json!({"file_path": "x.rs"}));
    texts(&mut view, 200, after);

    view
}

/// The run's head on row ROW of the stream (the stream scrolled back).
fn put_head_on(view: &mut View, width: u16, height: u16, row: usize) {
    stream_at(view, width, height);
    let head = *view
        .stream
        .drawn
        .hits
        .iter()
        .filter(|(_, hit)| matches!(hit, chat::Hit::Run(_)))
        .map(|(at, _)| at)
        .min()
        .expect("a run");
    let rows = usize::from(view.layout.stream_rect.height);

    view.stream.back = view.stream.drawn.rows.len() - (head - row) - rows;
}

#[test]
fn opening_a_section_scrolls_its_1st_row_to_the_top_on_every_screen_size() {
    for (i, (width, height)) in [(60, 30), (100, 24), (80, 16), (140, 50)].into_iter().enumerate() {
        let mut view = long_view(&format!("sectiontest-10{i}"), 40);

        put_head_on(&mut view, width, height, 3);
        let rows = stream_at(&mut view, width, height);

        assert_eq!(row_of(&rows, "explore"), 3, "{width}×{height}: {rows:#?}");

        click_stream(&mut view, 3);
        let rows = stream_at(&mut view, width, height);

        assert_eq!(row_of(&rows, "explore"), 0, "{width}×{height}: {rows:#?}");
        assert!(rows.iter().any(|row| row.contains("Read x.rs")), "open: {rows:#?}");
    }
}

#[test]
fn a_section_near_the_end_opens_with_its_last_row_on_the_bottom_row() {
    for (i, (width, height)) in [(60, 30), (100, 24), (140, 50)].into_iter().enumerate() {
        let mut view = long_view(&format!("sectiontest-20{i}"), 1);
        let rows = stream_at(&mut view, width, height);

        click_stream(&mut view, row_of(&rows, "explore"));
        let rows = stream_at(&mut view, width, height);
        let last = rows.len() - 1;

        assert!(rows.iter().any(|row| row.contains("explore")), "{rows:#?}");

        // the section and the rows below it fill the stream exactly (100×24): its 1st row on the
        // top row, the stream at its end
        if row_of(&rows, "explore") == 0 && rows.iter().any(|row| row.contains("line 200")) {
            assert!(!rows[last].contains('┄'), "{width}×{height}: {rows:#?}");
            assert!(rows[last - 1].starts_with("  ada"), "{width}×{height}: {rows:#?}");

            continue;
        }

        // the fold line of a scrolled stream holds the bottom row
        assert!(rows[last].contains('┄'), "{width}×{height}: {rows:#?}");
        assert!(rows[last - 1].contains("done"), "{width}×{height}: {rows:#?}");
        assert!(!rows.iter().any(|row| row.contains("line 200")), "{rows:#?}");
    }
}

#[test]
fn a_short_stream_stays_at_its_end() {
    let mut view = run_view("sectiontest-0002");
    let rows = stream_at(&mut view, WIDTH, HEIGHT);

    click_stream(&mut view, row_of(&rows, "explore"));
    stream_at(&mut view, WIDTH, HEIGHT);

    assert_eq!(view.stream.back, 0);
}

#[test]
fn folding_a_section_with_its_head_on_screen_keeps_the_scroll() {
    for (i, (width, height)) in [(60, 30), (100, 24), (140, 50)].into_iter().enumerate() {
        let mut view = long_view(&format!("sectiontest-30{i}"), 40);

        put_head_on(&mut view, width, height, 3);
        stream_at(&mut view, width, height);
        click_stream(&mut view, 3);
        let rows = stream_at(&mut view, width, height);
        let body = row_of(&rows, "Read x.rs");

        click_stream(&mut view, body);
        let rows = stream_at(&mut view, width, height);

        assert_eq!(row_of(&rows, "explore"), 0, "{width}×{height}: {rows:#?}");
        assert!(!rows.iter().any(|row| row.contains("Read x.rs")), "folded: {rows:#?}");
    }
}

#[test]
fn folding_a_section_with_its_head_above_the_screen_puts_its_head_on_the_top_row() {
    for (i, (width, height)) in [(60, 30), (100, 24), (140, 50)].into_iter().enumerate() {
        let mut view = long_view(&format!("sectiontest-40{i}"), 40);

        put_head_on(&mut view, width, height, 3);
        stream_at(&mut view, width, height);
        click_stream(&mut view, 3);
        stream_at(&mut view, width, height);
        view.stream.back -= 1;
        let rows = stream_at(&mut view, width, height);

        assert!(!rows[0].contains("explore"), "the head above: {rows:#?}");

        click_stream(&mut view, row_of(&rows, "Read x.rs"));
        let rows = stream_at(&mut view, width, height);

        assert_eq!(row_of(&rows, "explore"), 0, "{width}×{height}: {rows:#?}");
        assert!(!rows.iter().any(|row| row.contains("Read x.rs")), "folded: {rows:#?}");
    }
}
