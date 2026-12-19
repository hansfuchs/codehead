//! The search box, 1 look everywhere: a title row `search → PLACE` with the count right, below it
//! the query on the section's bg: a chevron, the query (a [`TextArea`] or a `String` with the
//! cursor at its end) or a muted hint while empty. The title is the accent while the box has the
//! keys. In 1 row: the query alone.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::UnicodeWidthStr;

use super::textarea::TextArea;
use super::theme;

/// The rows of a search box: the title, the query.
pub(crate) const HEIGHT: u16 = 2;

/// Cells of the chevron before the query.
const CHEVRON_WIDTH: u16 = 2;

/// What a search box says around its query.
pub(crate) struct Look<'text> {
    /// What it searches: the title's `→ PLACE`.
    pub place: &'text str,
    pub focused: bool,
    /// Empty without the keys: how to get in.
    pub hint: &'text str,
    /// Empty with the keys: what a query matches.
    pub matches: &'text str,
    pub count: &'text str,
}

impl Default for Look<'_> {
    fn default() -> Self {
        Look {
            place: "",
            focused: false,
            hint: "ctrl+f: search",
            matches: "",
            count: "",
        }
    }
}

/// `3 of 41` once QUERY holds a word, else nothing.
pub(crate) fn count(query: &str, shown: usize, total: usize) -> String {
    if query.trim().is_empty() {
        String::new()
    } else {
        format!("{shown} of {total}")
    }
}

/// The box of LOOK in AREA around INPUT.
pub(crate) fn draw_input(frame: &mut Frame, area: Rect, input: &mut TextArea, look: &Look) {
    let query = draw_frame(frame, area, look);

    input.style = Some(theme::text().bg(theme::section()));
    input.placeholder = look.matches.to_string();

    if look.focused || !input.is_empty() {
        input.render(frame, query, look.focused);
    } else {
        input.place(query);
        frame.render_widget(
            Paragraph::new(Span::styled(look.hint.to_string(), theme::muted())),
            query,
        );
    }
}

/// The box of LOOK in AREA around QUERY, edited in INPUT while focused. Else INPUT follows QUERY:
/// a click sets the cursor where it lands.
pub(crate) fn draw_query(frame: &mut Frame, area: Rect, (input, query): (&mut TextArea, &str), look: &Look) {
    if !look.focused && input.text() != query {
        input.set_text(query);
    }

    draw_input(frame, area, input, look);
}

/// The box of LOOK in AREA around TEXT, the cursor at its end while focused.
pub(crate) fn draw_text(frame: &mut Frame, area: Rect, text: &str, look: &Look) {
    let query = draw_frame(frame, area, look);
    let cursor = Span::styled("▏", theme::accent());

    let spans = match (text.is_empty(), look.focused) {
        (true, true) => vec![cursor, Span::styled(look.matches.to_string(), theme::muted())],
        (true, false) => vec![Span::styled(look.hint.to_string(), theme::muted())],
        (false, true) => vec![Span::styled(text.to_string(), theme::text()), cursor],
        (false, false) => vec![Span::styled(text.to_string(), theme::text())],
    };

    frame.render_widget(Paragraph::new(Line::from(spans)), query);
}

/// The words of QUERY in AREA's drawn rows marked: underlined accent, on a pill underlined alone.
/// shortcut: typed text only, a fuzzy match stays plain; take `fuzzy::spans` in a list that needs it.
pub(crate) fn mark(buf: &mut Buffer, area: Rect, query: &str) {
    let area = area.intersection(buf.area);
    let words: Vec<Vec<char>> = query
        .split_whitespace()
        .map(|word| word.chars().map(lower).collect())
        .collect();

    for y in area.top()..area.bottom() {
        let row: Vec<char> = (area.left()..area.right())
            .map(|x| buf[(x, y)].symbol().chars().next().map_or(' ', lower))
            .collect();

        for word in words.iter().filter(|word| word.len() <= row.len()) {
            row.windows(word.len())
                .enumerate()
                .filter(|(_, cells)| cells == word)
                .for_each(|(at, _)| mark_cells(buf, area.x + at as u16, y, word.len() as u16));
        }
    }
}

fn mark_cells(buf: &mut Buffer, left: u16, y: u16, count: u16) {
    let accent = theme::pal().accent;

    for x in left..left + count {
        let cell = &mut buf[(x, y)];

        if cell.bg != accent {
            cell.set_fg(accent);
        }

        cell.modifier |= Modifier::BOLD | Modifier::UNDERLINED;
    }
}

fn lower(character: char) -> char {
    character.to_lowercase().next().unwrap_or(character)
}

/// The title row, the query row's bg and chevron; the query's cells.
fn draw_frame(frame: &mut Frame, area: Rect, look: &Look) -> Rect {
    let title = Rect {
        height: area.height.min(HEIGHT).saturating_sub(1),
        ..area
    };
    let query = Rect {
        y: title.bottom(),
        height: area.height.min(1),
        ..area
    };

    draw_title(frame, title, look);
    theme::fill_over(frame.buffer_mut(), query, theme::section());

    let chevron = if look.focused { theme::accent() } else { theme::muted() };
    let inside = inset(query);

    frame.render_widget(Paragraph::new(Span::styled("›", chevron)), inside);

    Rect {
        x: inside.x + CHEVRON_WIDTH.min(inside.width),
        width: inside.width.saturating_sub(CHEVRON_WIDTH),
        ..inside
    }
}

/// `search → PLACE` in ROW, the count right. Too narrow for all: 0 place.
fn draw_title(frame: &mut Frame, row: Rect, look: &Look) {
    let title = if look.focused {
        theme::accent_bold()
    } else {
        theme::muted()
    };

    let inside = inset(row);
    let mut spans = vec![Span::styled("search", title)];
    let place = [
        Span::styled(" → ", theme::muted()),
        Span::styled(look.place, theme::bold()),
    ];
    let used = spans.iter().chain(&place).map(Span::width).sum::<usize>() + 1 + look.count.width();

    if !look.place.is_empty() && used <= usize::from(inside.width) {
        spans.extend(place);
    }

    theme::fill_over(frame.buffer_mut(), row, theme::pal().surface0);
    frame.render_widget(Paragraph::new(Line::from(spans)), inside);
    frame.render_widget(
        Paragraph::new(Line::styled(look.count, theme::muted()).right_aligned()),
        inside,
    );
}

/// ROW without 1 column at each end.
fn inset(row: Rect) -> Rect {
    Rect {
        x: row.x + 1.min(row.width),
        width: row.width.saturating_sub(2),
        ..row
    }
}

#[cfg(test)]
#[path = "filter_row_tests.rs"]
mod tests;
