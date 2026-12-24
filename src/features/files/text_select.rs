use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};

use super::View;
use crate::ui::markdown::Row;
use crate::ui::screen_select::ScreenSel;

/// The text preview's mouse selection, as in a chat pane: drag, 2 clicks a word, 3 the row; the release copies.
#[derive(Default)]
pub(super) struct TextSelect {
    sel: ScreenSel,
    /// The preview's body as last drawn: its area, its cells.
    body: Rect,
    cells: Buffer,
    /// What the selection lies on (file, scroll, area): a change clears it.
    on: String,
    /// The toast of the last copy.
    pub(super) copied: Option<String>,
    /// The copy buttons of code blocks (and inline code) on screen: a click copies their text.
    copies: Vec<(Rect, String)>,
    /// The last frame drew a text preview.
    pub(super) drawn: bool,
}

impl TextSelect {
    /// 0 text on screen (an image, a page): 0 to select or copy. The toast stays.
    pub(super) fn forget(&mut self) {
        *self = Self {
            copied: self.copied.take(),
            ..Self::default()
        };
    }
}

impl View {
    /// After the text preview of PATH is drawn in BODY: keeps its cells and copy buttons, paints the selection.
    pub(super) fn draw_text_select(&mut self, buf: &mut Buffer, body: Rect, path: &std::path::Path, rows: &[Row]) {
        let select = &mut self.text_preview.select;
        let on = format!("{} {} {body:?}", path.display(), self.text_preview.scroll);

        if on != select.on {
            select.on = on;
            select.sel.clear();
        }

        select.drawn = true;
        select.body = body;
        select.cells = cells_of(buf, body);

        select.copies = rows
            .iter()
            .zip(body.y..)
            .flat_map(|(row, y)| {
                row.copies
                    .iter()
                    .map(move |(start, end, text)| (Rect::new(body.x + start, y, end - start, 1), text.clone()))
            })
            .collect();

        select.sel.paint(body, buf);
    }

    /// A mouse event for the text preview's selection. True: the selection took it.
    pub(super) fn text_select_mouse(&mut self, event: MouseEvent) -> bool {
        let select = &mut self.text_preview.select;
        let at = Position::new(event.column, event.row);
        let wheel = matches!(event.kind, MouseEventKind::ScrollDown | MouseEventKind::ScrollUp);
        let on_body = select.body.contains(at) && !wheel;

        let press = matches!(event.kind, MouseEventKind::Down(_));

        if !on_body && !select.sel.is_dragging() && press {
            select.sel.clear();
        }

        if !on_body && !select.sel.is_dragging() {
            return false;
        }

        let button = select.copies.iter().find(|(rect, _)| rect.contains(at));

        if let Some((_, text)) = button.filter(|_| matches!(event.kind, MouseEventKind::Down(MouseButton::Left))) {
            select.copied = Some(copy(text));
            return true;
        }

        if let Some(text) = select.sel.mouse(event, select.body, &select.cells) {
            select.copied = Some(copy(&text));
        }

        true
    }

    /// The toast of the last copy, once.
    pub(super) fn take_copied(&mut self) -> Option<String> {
        self.text_preview.select.copied.take()
    }
}

/// A copy of the cells of BUF in AREA.
fn cells_of(buf: &Buffer, area: Rect) -> Buffer {
    let mut cells = Buffer::empty(area);

    for position in area.positions() {
        cells[position] = buf[position].clone();
    }

    cells
}

/// TEXT to the clipboard: the toast.
fn copy(text: &str) -> String {
    if crate::infra::clip::copy(text) {
        format!("copied {} chars", text.chars().count())
    } else {
        "0 clipboard tools found (wl-copy, xclip, xsel)".into()
    }
}
