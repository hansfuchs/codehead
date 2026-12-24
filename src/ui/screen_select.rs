//! Mouse selection of drawn text in 1 area of the screen: a drag, 2 clicks a word, 3 clicks the row.

use std::time::{Duration, Instant};

use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use unicode_width::UnicodeWidthStr;

use crate::ui::theme;

#[derive(Default)]
pub(crate) struct ScreenSel {
    /// Start, end (screen cells, in the area). Equal: 0 selection.
    sel: Option<(Position, Position)>,
    drag: bool,
    clicks: Option<(Instant, Position, u8)>,
}

impl ScreenSel {
    pub(crate) fn clear(&mut self) {
        self.sel = None;
        self.drag = false;
    }

    pub(crate) fn is_dragging(&self) -> bool {
        self.drag
    }

    /// A mouse event over AREA. Some(text): copy it. The caller sends only events in AREA, or any while dragging.
    pub(crate) fn mouse(&mut self, event: MouseEvent, area: Rect, buf: &Buffer) -> Option<String> {
        mouse_event(event, area, buf, self)
    }

    /// Start, end in reading order.
    fn range(&self) -> Option<(Position, Position)> {
        let (start, end) = self.sel?;

        Some(if (start.y, start.x) <= (end.y, end.x) {
            (start, end)
        } else {
            (end, start)
        })
    }

    /// The cells of row Y (in AREA) the selection covers: x from, x to (inclusive).
    fn cols(&self, area: Rect, y: u16) -> Option<(u16, u16)> {
        let (start, end) = self.range()?;
        if y < start.y || y > end.y {
            return None;
        }

        let x0 = if y == start.y { start.x } else { area.x };

        let x1 = if y == end.y {
            end.x
        } else {
            area.right().saturating_sub(1)
        };

        Some((x0, x1))
    }

    /// The selected text of BUF: per row its cells, trimmed at the end; blank rows at the ends off.
    pub(crate) fn text(&self, area: Rect, buf: &Buffer) -> Option<String> {
        selection_text(self, area, buf)
    }

    /// The selection in BUF: accent cells (as the chat's selection).
    pub(crate) fn paint(&self, area: Rect, buf: &mut Buffer) {
        paint_selection(self, area, buf);
    }
}

/// 1 character per cell: a wide one in both of its cells.
fn row_chars(buf: &Buffer, area: Rect, y: u16) -> Vec<char> {
    let mut chars = Vec::new();

    for x in area.x..area.right() {
        let symbol = buf.cell((x, y)).map_or(" ", |cell| cell.symbol());

        if covered(buf, area, x, y) {
            chars.extend(chars.last().copied());
        } else {
            chars.push(symbol.chars().next().unwrap_or(' '));
        }
    }

    chars
}

/// The cell at (X, Y) is the 2nd one of a wide character.
fn covered(buf: &Buffer, area: Rect, x: u16, y: u16) -> bool {
    x > area.x && buf.cell((x - 1, y)).is_some_and(|cell| cell.symbol().width() > 1)
}

#[cfg(test)]
#[path = "screen_select_tests.rs"]
mod tests;

fn selection_text(selection: &ScreenSel, area: Rect, buf: &Buffer) -> Option<String> {
    let (start, end) = selection.range()?;
    let mut out = Vec::new();

    for y in start.y..=end.y {
        let Some((x0, x1)) = selection.cols(area, y) else {
            continue;
        };

        let row: String = (x0..=x1)
            .filter(|&x| !covered(buf, area, x, y))
            .filter_map(|x| buf.cell((x, y)).map(|cell| cell.symbol().to_string()))
            .collect();

        out.push(row.trim_end().to_string());
    }

    let text = out.join("\n").trim_matches('\n').to_string();

    (!text.trim().is_empty()).then_some(text)
}

fn paint_selection(selection: &ScreenSel, area: Rect, buf: &mut Buffer) {
    let Some((start, end)) = selection.range() else {
        return;
    };
    if start == end {
        return;
    }

    let style = theme::pill();

    for y in start.y.max(area.y)..=end.y.min(area.bottom().saturating_sub(1)) {
        paint_row(selection, area, buf, style, y);
    }
}

fn paint_row(selection: &ScreenSel, area: Rect, buf: &mut Buffer, style: ratatui::prelude::Style, y: u16) {
    let Some((x0, x1)) = selection.cols(area, y) else {
        return;
    };

    for x in x0..=x1.min(area.right().saturating_sub(1)) {
        if let Some(cell) = buf.cell_mut((x, y)) {
            cell.set_style(style);
        }
    }
}

fn mouse_press(at: Position, area: Rect, buf: &Buffer, selection: &mut ScreenSel) -> Option<String> {
    let clicks = match selection.clicks {
        Some((last, last_at, last_count)) if last_at == at && last.elapsed() < Duration::from_millis(400) => {
            last_count % 3 + 1
        }
        _ => 1,
    };

    selection.clicks = Some((Instant::now(), at, clicks));

    match clicks {
        2 => {
            let row = row_chars(buf, area, at.y);
            let i = usize::from(at.x - area.x);

            if row.get(i).is_none_or(|ch| ch.is_whitespace()) {
                selection.sel = None;
                return None;
            }

            let start = (0..i)
                .rev()
                .take_while(|&j| !row[j].is_whitespace())
                .last()
                .unwrap_or(i);
            let end = (i..row.len())
                .take_while(|&j| !row[j].is_whitespace())
                .last()
                .unwrap_or(i);

            selection.sel = Some((
                Position {
                    x: area.x + start as u16,
                    y: at.y,
                },
                Position {
                    x: area.x + end as u16,
                    y: at.y,
                },
            ));
            selection.drag = false;
            selection.text(area, buf)
        }
        3 => {
            selection.sel = Some((
                Position { x: area.x, y: at.y },
                Position {
                    x: area.right().saturating_sub(1),
                    y: at.y,
                },
            ));
            selection.drag = false;
            selection.text(area, buf)
        }
        _ => {
            selection.sel = Some((at, at));
            selection.drag = true;
            None
        }
    }
}

fn mouse_event(event: MouseEvent, area: Rect, buf: &Buffer, selection: &mut ScreenSel) -> Option<String> {
    let at = Position {
        x: event.column.clamp(area.x, area.right().saturating_sub(1)),
        y: event.row.clamp(area.y, area.bottom().saturating_sub(1)),
    };

    match event.kind {
        MouseEventKind::Down(MouseButton::Left) => mouse_press(at, area, buf, selection),
        MouseEventKind::Drag(MouseButton::Left) if selection.drag => {
            if let Some((from, _)) = selection.sel {
                selection.sel = Some((from, at));
            }

            None
        }
        MouseEventKind::Up(MouseButton::Left) if selection.drag => {
            selection.drag = false;

            match selection.sel {
                Some((from, to)) if from != to => selection.text(area, buf),
                _ => {
                    selection.sel = None;
                    None
                }
            }
        }
        _ => None,
    }
}
