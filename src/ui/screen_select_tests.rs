use super::*;
use ratatui::crossterm::event::KeyModifiers;

fn event_of(kind: MouseEventKind, x: u16, y: u16) -> MouseEvent {
    MouseEvent {
        kind,
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    }
}

#[test]
fn a_drag_copies_the_cells_and_clicks_a_word_or_the_row() {
    let area = Rect::new(0, 0, 20, 3);
    let mut buf = Buffer::empty(area);

    buf.set_string(0, 0, "hello world", ratatui::style::Style::default());
    buf.set_string(0, 1, "second row here", ratatui::style::Style::default());
    let mut selection = ScreenSel::default();

    assert_eq!(
        selection.mouse(event_of(MouseEventKind::Down(MouseButton::Left), 6, 0), area, &buf),
        None
    );

    selection.mouse(event_of(MouseEventKind::Drag(MouseButton::Left), 5, 1), area, &buf);

    assert_eq!(
        selection
            .mouse(event_of(MouseEventKind::Up(MouseButton::Left), 5, 1), area, &buf)
            .as_deref(),
        Some("world\nsecond")
    );

    // 2 clicks: the word
    selection.mouse(event_of(MouseEventKind::Down(MouseButton::Left), 9, 1), area, &buf);
    selection.mouse(event_of(MouseEventKind::Up(MouseButton::Left), 9, 1), area, &buf);

    assert_eq!(
        selection
            .mouse(event_of(MouseEventKind::Down(MouseButton::Left), 9, 1), area, &buf)
            .as_deref(),
        Some("row")
    );

    // 3 clicks: the row
    assert_eq!(
        selection
            .mouse(event_of(MouseEventKind::Down(MouseButton::Left), 9, 1), area, &buf)
            .as_deref(),
        Some("second row here")
    );

    // the paint: accent cells of the row
    selection.paint(area, &mut buf);

    assert_eq!(buf[(0, 1)].bg, theme::pal().accent);
    assert_ne!(buf[(0, 0)].bg, theme::pal().accent);
}

#[test]
fn wide_characters_are_copied_without_gaps() {
    let area = Rect::new(0, 0, 12, 1);
    let mut buf = Buffer::empty(area);

    buf.set_string(0, 0, "日本語 ok", ratatui::style::Style::default());
    let mut selection = ScreenSel::default();

    selection.mouse(event_of(MouseEventKind::Down(MouseButton::Left), 0, 0), area, &buf);
    selection.mouse(event_of(MouseEventKind::Drag(MouseButton::Left), 11, 0), area, &buf);

    assert_eq!(selection.text(area, &buf).as_deref(), Some("日本語 ok"));
    assert_eq!(row_chars(&buf, area, 0)[..7], ['日', '日', '本', '本', '語', '語', ' ']);
}
