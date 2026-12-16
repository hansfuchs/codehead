//! The filter row of a list, 1 look everywhere: an accent chevron, the query (a [`TextArea`] or
//! a `String` with the cursor at its end), a muted hint while empty, the count right.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::UnicodeWidthStr;

use super::textarea::TextArea;
use super::theme;

/// Cells of the chevron before the query.
pub(crate) const CHEVRON_WIDTH: u16 = 2;

/// The chevron in ROW, COUNT right; the query's cells between them.
pub(crate) fn frame_row(frame: &mut Frame, row: Rect, count: &str) -> Rect {
    let count_width = count.width() as u16;

    frame.render_widget(
        Paragraph::new(Span::styled("› ", theme::accent())),
        Rect {
            width: CHEVRON_WIDTH.min(row.width),
            ..row
        },
    );

    if count_width > 0 {
        frame.render_widget(
            Paragraph::new(Line::styled(count.to_string(), theme::muted()).right_aligned()),
            row,
        );
    }

    Rect {
        x: row.x + CHEVRON_WIDTH.min(row.width),
        width: row.width.saturating_sub(CHEVRON_WIDTH + count_width),
        ..row
    }
}

/// ROW as the filter of INPUT: unfocused + empty, HINT in its place.
pub(crate) fn draw_input(frame: &mut Frame, row: Rect, input: &mut TextArea, focused: bool, hint: &str, count: &str) {
    let query = frame_row(frame, row, count);

    if focused || !input.is_empty() || hint.is_empty() {
        input.render(frame, query, focused);
    } else {
        input.place(query);
        frame.render_widget(Paragraph::new(Span::styled(hint.to_string(), theme::muted())), query);
    }
}

/// ROW as the filter QUERY, edited in INPUT while FOCUSED. Else INPUT follows QUERY: a click sets
/// the cursor where it lands.
pub(crate) fn draw_query(
    frame: &mut Frame,
    row: Rect,
    (input, query): (&mut TextArea, &str),
    focused: bool,
    hint: &str,
    count: &str,
) {
    if !focused && input.text() != query {
        input.set_text(query);
    }

    draw_input(frame, row, input, focused, hint, count);
}

/// ROW as the filter of TEXT (the cursor at its end while FOCUSED): unfocused + empty, HINT.
pub(crate) fn draw_text(frame: &mut Frame, row: Rect, text: &str, focused: bool, hint: &str, count: &str) {
    let query = frame_row(frame, row, count);

    let mut spans = if text.is_empty() && !focused {
        vec![Span::styled(hint.to_string(), theme::muted())]
    } else {
        vec![Span::styled(text.to_string(), theme::text())]
    };

    if focused {
        spans.push(Span::styled("▏", theme::accent()));
    }

    frame.render_widget(Paragraph::new(Line::from(spans)), query);
}
