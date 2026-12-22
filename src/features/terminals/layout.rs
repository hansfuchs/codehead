//! Where the code tab's panes are: the editor, the chat or form, the terminals and their tiles.

use ratatui::layout::Rect;

/// The column on a wide screen, on a narrower one, each with the screen it needs.
const WIDE: (u16, u16) = (46, 118);
pub(super) const NARROW: (u16, u16) = (38, 98);
pub(crate) const SHEET_ROWS: u16 = 17;
/// What the editor keeps of a wide column and of a high panel.
const EDITOR_COLUMNS: u16 = 60;
const EDITOR_ROWS: u16 = 10;
const PANEL_ROWS: u16 = 9;
/// The panel under the chat in 1 column: title, 8 lines, hints, actions.
const STACKED_ROWS: u16 = 11;
/// Under this many rows an editor and a panel below it are both too low to use.
const SPLIT_ROWS: u16 = 19;
/// Under this many rows the column's title and actions do not fit: the editor keeps them.
const LEAST_ROWS: u16 = 3;
/// A tile: its title, 8 lines and the row to the next in the column; 40 columns and a line at the bottom.
const TILE_ROWS: u16 = 10;
const TILE_COLUMNS: u16 = 41;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Shape {
    pub bottom: bool,
    pub wider: i16,
    pub taller: i16,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Wants {
    /// The chat or form is shown: the fewest rows it is usable in.
    pub chat: Option<u16>,
    pub chat_keys: bool,
    pub terminals: bool,
    pub terminal_keys: bool,
    pub shape: Shape,
}

/// The panes' places; one that is not shown is empty.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Layout {
    pub editor: Rect,
    pub chat: Rect,
    pub panel: Rect,
    /// The panel is in the column at the right.
    pub side: bool,
}

pub(crate) fn has_column(screen: u16) -> bool {
    screen >= NARROW.1
}

/// The narrowest and the widest column on this SCREEN.
fn column_bounds(screen: u16) -> (u16, u16) {
    let least = if screen >= WIDE.1 { WIDE.0 } else { NARROW.0 };

    (least, least.max(screen - EDITOR_COLUMNS))
}

/// A step wider (or higher) that changes nothing on this screen is not taken: the way back needs as many.
pub(crate) fn resized(shape: Shape, body: Rect, step: i16) -> Shape {
    if shape.bottom || !has_column(body.width) {
        let highest = body.height.saturating_sub(EDITOR_ROWS).max(PANEL_ROWS) as i16;
        let base = (body.height / 3 + 1) as i16;
        let now = (base + shape.taller).clamp(PANEL_ROWS as i16, highest);
        let taller = (now + step).clamp(PANEL_ROWS as i16, highest) - base;

        return Shape { taller, ..shape };
    }

    let (least, most) = column_bounds(body.width);
    let now = (least as i16 + shape.wider).clamp(least as i16, most as i16);
    let wider = (now + step).clamp(least as i16, most as i16) - least as i16;

    Shape { wider, ..shape }
}

pub(crate) fn layout(body: Rect, wants: Wants) -> Layout {
    if body.height < LEAST_ROWS {
        return alone(body);
    }

    if has_column(body.width) {
        return in_column(body, wants);
    }

    if wants.chat.is_some() && (wants.chat_keys || !wants.terminals) {
        let (editor, chat) = below(body, SHEET_ROWS.min(body.height / 2));

        return Layout {
            editor,
            chat,
            ..Layout::default()
        };
    }

    if wants.terminals {
        return at_bottom(body, body, wants);
    }

    alone(body)
}

fn alone(body: Rect) -> Layout {
    Layout {
        editor: body,
        ..Layout::default()
    }
}

fn in_column(body: Rect, wants: Wants) -> Layout {
    let side = wants.terminals && !wants.shape.bottom;
    if wants.chat.is_none() && !side {
        return if wants.terminals {
            at_bottom(body, body, wants)
        } else {
            alone(body)
        };
    }

    let (least, most) = column_bounds(body.width);

    let width = if side {
        (least as i16)
            .saturating_add(wants.shape.wider)
            .clamp(least as i16, most as i16) as u16
    } else {
        least
    };

    let editor = Rect {
        width: body.width - width,
        ..body
    };
    let column = Rect {
        x: editor.right(),
        width,
        ..body
    };

    if !side {
        let layout = if wants.terminals {
            at_bottom(body, editor, wants)
        } else {
            alone(editor)
        };

        return Layout { chat: column, ..layout };
    }

    let (chat, panel) = match wants.chat {
        None => (Rect::default(), column),
        Some(rows) => stacked(column, rows, wants.terminal_keys),
    };

    Layout {
        editor,
        chat,
        panel,
        side,
    }
}

/// COLUMN as the chat over the terminals; without room for both, the one with the keys.
fn stacked(column: Rect, chat_rows: u16, terminal_keys: bool) -> (Rect, Rect) {
    if column.height < chat_rows + STACKED_ROWS {
        return if terminal_keys {
            (Rect::default(), column)
        } else {
            (column, Rect::default())
        };
    }

    let top = (column.height - STACKED_ROWS).min(chat_rows.max(column.height / 2));
    let (upper, panel) = below(column, column.height - top);
    let chat = Rect {
        height: upper.height - 1,
        ..upper
    };

    (chat, panel)
}

/// The panel under the editor, in the editor's part of BODY.
fn at_bottom(body: Rect, part: Rect, wants: Wants) -> Layout {
    if body.height < SPLIT_ROWS {
        return if wants.terminal_keys {
            Layout {
                panel: part,
                ..Layout::default()
            }
        } else {
            alone(part)
        };
    }

    let wanted = ((body.height / 3 + 1) as i16)
        .saturating_add(wants.shape.taller)
        .max(PANEL_ROWS as i16) as u16;
    let (editor, panel) = below(part, wanted.min(body.height - EDITOR_ROWS));

    Layout {
        editor,
        panel,
        ..Layout::default()
    }
}

/// AREA without its last ROWS, and these.
fn below(area: Rect, rows: u16) -> (Rect, Rect) {
    let upper = Rect {
        height: area.height - rows,
        ..area
    };
    let lower = Rect {
        y: upper.bottom(),
        height: rows,
        ..area
    };

    (upper, lower)
}

impl Layout {
    /// The rows of the tiles in the column: under the empty first row (the chat's gap row has that job), over the actions.
    fn tile_rows(&self) -> Rect {
        let lead = u16::from(self.chat.is_empty());

        Rect {
            x: self.panel.x + 1,
            y: self.panel.y + lead,
            width: self.panel.width.saturating_sub(2),
            height: self.panel.height.saturating_sub(2 + 2 * lead),
        }
    }

    /// The row of the actions under the tiles in the column.
    pub(crate) fn actions(&self) -> Rect {
        let tiles = self.tile_rows();

        Rect {
            y: tiles.bottom() + 1,
            height: 1,
            ..tiles
        }
    }

    /// How many tiles have room.
    pub(crate) fn fits(&self) -> usize {
        let count = if self.side {
            (self.tile_rows().height + 1) / TILE_ROWS
        } else {
            (self.panel.width + 1) / TILE_COLUMNS
        };

        count.max(1) as usize
    }

    /// The tiles drawn of a group of LEN with the current one at AT: each (place in the group, area).
    pub(crate) fn tiles(&self, len: usize, at: usize) -> Vec<(usize, Rect)> {
        let fit = len.min(self.fits());
        if fit == 0 || self.panel.is_empty() {
            return Vec::new();
        }

        let from = (at - at % fit).min(len - fit);

        (0..fit).map(|i| (from + i, self.tile(i as u16, fit as u16))).collect()
    }

    fn tile(&self, i: u16, fit: u16) -> Rect {
        let last = i + 1 == fit;

        if self.side {
            return self.row_tile(i, fit);
        }

        let width = (self.panel.width + 1) / fit;
        let left = i * width;
        let right = if last { self.panel.width } else { left + width - 1 };

        Rect {
            x: self.panel.x + left,
            width: right - left,
            ..self.panel
        }
    }

    fn row_tile(&self, i: u16, fit: u16) -> Rect {
        let rows = self.tile_rows();
        let step = (rows.height + 1) / fit;
        let last = i + 1 == fit;

        Rect {
            y: rows.y + i * step,
            height: if last { rows.height - i * step } else { step - 1 },
            ..rows
        }
    }
}

/// The text of TILE: 1 column in at each side, under its title.
pub(crate) fn text(tile: Rect) -> Rect {
    Rect {
        x: tile.x + 1,
        y: tile.y + 1,
        width: tile.width.saturating_sub(2),
        height: tile.height.saturating_sub(1),
    }
}

#[cfg(test)]
#[path = "terminals_layout_tests.rs"]
mod tests;
