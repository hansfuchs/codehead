use super::*;
use ratatui::backend::TestBackend;

const WIDTH: u16 = 60;
const HEIGHT: u16 = 30;

pub(super) fn buffer(view: &mut View) -> ratatui::buffer::Buffer {
    let mut term = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();

    term.draw(|frame| view.draw(frame)).unwrap();
    term.backend().buffer().clone()
}

pub(super) fn text(buf: &ratatui::buffer::Buffer) -> Vec<String> {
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

pub(super) fn mouse(view: &mut View, kind: MouseEventKind, x: u16, y: u16) {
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

pub(super) fn row_of(rows: &[String], needle: &str) -> u16 {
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
pub(super) fn run_view(id: &str) -> View {
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new(id, Path::new("/tmp"), "t", tx);

    view.agents.members = vec!["ada".into()];
    view.thread.push(&store::Event {
        ts: 1,
        agent: Some("ada".into()),
        kind: store::Kind::TurnStart,
    });
    tool(&mut view, "1", "Read", serde_json::json!({"file_path": "src/w.rs"}));
    tool(&mut view, "2", "Read", serde_json::json!({"file_path": "src/x.rs"}));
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
fn only_the_top_row_of_a_section_is_a_target() {
    let mut view = run_view("sectiontest-0000");

    view.prompt.input.set_text("a draft");
    let rows = text(&buffer(&mut view));
    let head = row_of(&rows, "looked");
    let row = view.row_at(head).unwrap();
    let right = view.layout.stream_rect.x + drawn_cols(&view.stream.drawn.rows[row].line).end;

    mouse(&mut view, MouseEventKind::Down(MouseButton::Left), right, head);
    mouse(&mut view, MouseEventKind::Up(MouseButton::Left), right, head);

    assert!(view.stream.open.is_empty(), "right of the text: 0 toggle");

    click(&mut view, head);
    let rows = text(&buffer(&mut view));
    let head = row_of(&rows, "looked");
    let body = row_of(&rows, "x.rs");

    assert!(body > head, "the run opened: {rows:#?}");

    mouse(&mut view, MouseEventKind::Moved, 10, body);

    assert!(lit(&buffer(&mut view)).is_empty(), "the body is no target");

    mouse(&mut view, MouseEventKind::Moved, 10, head);

    assert_eq!(lit(&buffer(&mut view)), [head]);

    click(&mut view, body);
    let rows = text(&buffer(&mut view));

    assert!(
        rows.iter().any(|row| row.contains("x.rs")),
        "a click on the body keeps it open: {rows:#?}"
    );
    assert_eq!(view.prompt.input.text(), "a draft");
}

#[test]
fn a_drag_over_an_open_run_selects_and_keeps_it_open() {
    let mut view = run_view("sectiontest-0001");
    let rows = text(&buffer(&mut view));

    click(&mut view, row_of(&rows, "looked"));
    let rows = text(&buffer(&mut view));
    let body = row_of(&rows, "x.rs");

    mouse(&mut view, MouseEventKind::Down(MouseButton::Left), 4, body);
    mouse(&mut view, MouseEventKind::Drag(MouseButton::Left), 20, body);
    mouse(&mut view, MouseEventKind::Up(MouseButton::Left), 20, body);
    let rows = text(&buffer(&mut view));

    assert!(rows.iter().any(|row| row.contains("x.rs")), "still open: {rows:#?}");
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
    tool(&mut view, "1", "Read", serde_json::json!({"file_path": "src/w.rs"}));
    tool(&mut view, "2", "Read", serde_json::json!({"file_path": "src/x.rs"}));
    texts(&mut view, 200, after);

    view
}

/// As `long_view`, its run is higher than a screen.
fn tall_view(id: &str) -> View {
    let mut view = long_view(id, 0);

    for i in 0..30 {
        tool(
            &mut view,
            &format!("more{i}"),
            "Read",
            serde_json::json!({"file_path": format!("f{i}.rs")}),
        );
    }

    texts(&mut view, 200, 40);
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

const SCREENS: [(u16, u16); 3] = [(60, 30), (100, 24), (140, 50)];

#[test]
fn a_section_that_fits_opens_and_closes_without_a_scroll() {
    for (i, (width, height)) in SCREENS.into_iter().enumerate() {
        let mut view = long_view(&format!("sectiontest-10{i}"), 40);

        put_head_on(&mut view, width, height, 3);

        for open in [true, false] {
            stream_at(&mut view, width, height);
            click_stream(&mut view, 3);
            let rows = stream_at(&mut view, width, height);

            assert_eq!(row_of(&rows, "looked"), 3, "{width}×{height}: {rows:#?}");
            assert_eq!(rows.iter().any(|row| row.contains("x.rs")), open, "{rows:#?}");
        }
    }
}

#[test]
fn a_section_that_reaches_below_the_screen_scrolls_by_the_missing_rows() {
    for (i, (width, height)) in SCREENS.into_iter().enumerate() {
        let mut view = long_view(&format!("sectiontest-20{i}"), 40);
        let rows = stream_at(&mut view, width, height).len();

        put_head_on(&mut view, width, height, rows - 2);
        stream_at(&mut view, width, height);
        click_stream(&mut view, rows as u16 - 2);
        let drawn = stream_at(&mut view, width, height);

        // the fold line of a scrolled stream holds the bottom row
        assert!(drawn[rows - 1].contains('┄'), "{width}×{height}: {drawn:#?}");
        assert!(drawn[rows - 3].contains("x.rs"), "{width}×{height}: {drawn:#?}");
        assert!(row_of(&drawn, "looked") > 0, "{width}×{height}: {drawn:#?}");
    }
}

#[test]
fn a_section_higher_than_the_screen_keeps_its_head_on_the_top_row() {
    let mut view = tall_view("sectiontest-0003");

    put_head_on(&mut view, 80, 16, 4);
    stream_at(&mut view, 80, 16);
    click_stream(&mut view, 4);
    let rows = stream_at(&mut view, 80, 16);

    assert_eq!(row_of(&rows, "looked"), 0, "{rows:#?}");

    view.stream.back -= 5;
    let rows = stream_at(&mut view, 80, 16);

    assert_eq!(row_of(&rows, "looked"), 0, "still there in its middle: {rows:#?}");

    click_stream(&mut view, 0);
    let rows = stream_at(&mut view, 80, 16);

    assert_eq!(row_of(&rows, "looked"), 4, "back where it was opened: {rows:#?}");
}

#[test]
fn a_section_opened_at_the_end_of_the_chat_is_not_pushed_away() {
    let mut view = long_view("sectiontest-0004", 1);
    let rows = stream_at(&mut view, 80, 24);

    click_stream(&mut view, row_of(&rows, "looked"));
    let rows = stream_at(&mut view, 80, 24);
    let head = row_of(&rows, "looked");

    texts(&mut view, 300, 5);
    view.stream.dirty = true;
    let rows = stream_at(&mut view, 80, 24);

    assert_eq!(row_of(&rows, "looked"), head, "{rows:#?}");

    view.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    let rows = stream_at(&mut view, 80, 24);

    assert!(rows.iter().any(|row| row.contains("line 304")), "esc: live: {rows:#?}");
}

#[test]
fn a_short_stream_stays_at_its_end() {
    let mut view = run_view("sectiontest-0002");
    let rows = stream_at(&mut view, WIDTH, HEIGHT);

    click_stream(&mut view, row_of(&rows, "looked"));
    stream_at(&mut view, WIDTH, HEIGHT);

    assert_eq!(view.stream.back, 0);
}
