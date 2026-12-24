//! The rail of a sequence: 1 row per node, loops and gate outcomes as arcs right of the titles.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub(crate) use super::rail_arcs::{Arc, arcs, arcs_width};
use crate::ui::theme;

#[derive(Clone, Debug, Default)]
pub(crate) struct Row {
    pub mark: (String, Style),
    pub title: String,
    pub title_style: Style,
    /// Shown right of the title, before the arcs.
    pub tags: Vec<(String, Style)>,
}

/// Draws ROWS from OFFSET into AREA, row CURSOR highlighted; returns the drawn rows as (rect, row index).
pub(crate) fn draw(
    buf: &mut Buffer,
    area: Rect,
    rows: &[Row],
    arcs: &[Arc],
    cursor: Option<usize>,
    focus: bool,
    offset: usize,
) -> Vec<(Rect, usize)> {
    let mut hits = Vec::new();

    if area.width < 12 || area.height == 0 {
        return hits;
    }

    // arcs: shortest span innermost (column 0 = nearest the titles)
    let mut order: Vec<usize> = (0..arcs.len()).collect();

    order.sort_by_key(|&arc| (arcs[arc].from.abs_diff(arcs[arc].to), arcs[arc].from));
    let arcs_w = arcs_width(arcs).min(area.width / 2);

    // the titles' column: as wide as the widest row, but the labels keep 12+ columns
    let natural = rows
        .iter()
        .map(|row| {
            3 + row.mark.0.width()
                + 1
                + row.title.width()
                + row.tags.iter().map(|(tag, _)| tag.width() + 1).sum::<usize>()
                + 1
        })
        .max()
        .unwrap_or(10) as u16;

    let room = if arcs.is_empty() {
        area.width
    } else {
        area.width.saturating_sub(arcs_w + 13)
    };

    let text_w = natural.min(room).max(10).min(area.width);
    let shown = usize::from(area.height);

    for (index, row) in rows.iter().enumerate().skip(offset).take(shown) {
        let y = area.y + (index - offset) as u16;
        let row_area = Rect { y, height: 1, ..area };

        draw_row(buf, row_area, text_w, cursor == Some(index), focus, index, row);
        hits.push((row_area, index));
    }

    let ax = area.x + text_w + 1;

    let row_y = |i: usize| (i >= offset && i < offset + shown).then(|| area.y + (i - offset) as u16);

    for (col, &arc_index) in order.iter().enumerate() {
        let cx = ax + 2 + 3 * col as u16;
        if cx >= area.right() {
            break;
        }

        draw_arc(buf, area, &arcs[arc_index], ax, cx, arcs_w, row_y);
    }

    hits
}

fn draw_arc(
    buf: &mut Buffer,
    area: Rect,
    arc: &Arc,
    ax: u16,
    cx: u16,
    arcs_w: u16,
    row_y: impl Fn(usize) -> Option<u16>,
) {
    let style = if arc.loops {
        theme::fg(theme::pal().info())
    } else {
        theme::fg(theme::pal().attention())
    };

    let set = |buf: &mut Buffer, x: u16, y: u16, symbol: &str| {
        if x < area.right() {
            buf[(x, y)].set_symbol(symbol).set_style(style);
        }
    };

    if arc.from == arc.to {
        if let Some(y) = row_y(arc.from) {
            set(buf, ax, y, "↺");
        }
    } else {
        for (i, y) in (arc.from.min(arc.to)..=arc.from.max(arc.to)).filter_map(|i| Some((i, row_y(i)?))) {
            draw_arc_row(buf, arc, i, y, ax, cx, set);
        }
    }

    // the label right of every arc column, on the source row
    if let Some(y) = row_y(arc.from) {
        draw_arc_label(buf, area, arc, ax, arcs_w, y, style);
    }
}

fn draw_row(buf: &mut Buffer, row_area: Rect, text_w: u16, on: bool, focus: bool, index: usize, row: &Row) {
    let base = rail_row_style(on, focus);

    clear_selected_row(buf, row_area, on, base);

    let mut x = row_area.x;

    let put = |buf: &mut Buffer, x: &mut u16, text: &str, style: Style, end: u16| {
        let style = if on {
            base.patch(Style {
                fg: style.fg.filter(|_| !focus),
                ..Style::default()
            })
        } else {
            style
        };

        put_text(buf, x, row_area.y, text, style, end);
    };

    let end = row_area.x + text_w;

    put(buf, &mut x, &format!("{:>2} ", index + 1), theme::muted(), end);
    put(buf, &mut x, &format!("{} ", row.mark.0), row.mark.1, end);
    let tags_w: u16 = row.tags.iter().map(|(tag, _)| tag.width() as u16 + 1).sum();
    let title_end = end.saturating_sub(tags_w).max(x + 4);
    let title = crate::ui::thread_card::fit(&row.title, usize::from(title_end.saturating_sub(x)));

    put(
        buf,
        &mut x,
        &title,
        if row.title_style == Style::default() {
            theme::text()
        } else {
            row.title_style
        },
        title_end,
    );
    x = x.max(title_end);

    for (tag, style) in &row.tags {
        put(buf, &mut x, " ", Style::default(), end);
        put(buf, &mut x, tag, *style, end);
    }
}

/// Row I of ARC at Y, from the titles (AX) to its column CX.
fn draw_arc_row(
    buf: &mut Buffer,
    arc: &Arc,
    i: usize,
    y: u16,
    ax: u16,
    cx: u16,
    set: impl Fn(&mut Buffer, u16, u16, &str),
) {
    if i != arc.from && i != arc.to {
        set(buf, cx, y, "│");
        return;
    }

    // the end rows: a horizontal run to the column, the corner, the arrow at the target
    set(buf, ax, y, if i == arc.to { "◀" } else { "─" });

    for x in ax + 1..cx {
        let cur = buf[(x, y)].symbol().to_string();

        set(buf, x, y, crossing_symbol(&cur));
    }

    set(buf, cx, y, if i == arc.from.min(arc.to) { "┐" } else { "┘" });
}

/// TEXT at X, Y in STYLE, cut before END; X moves behind it.
fn put_text(buf: &mut Buffer, x: &mut u16, y: u16, text: &str, style: Style, end: u16) {
    for ch in text.chars() {
        let char_w = ch.width().unwrap_or(0) as u16;
        if *x + char_w > end {
            break;
        }

        buf[(*x, y)].set_symbol(&printable(ch)).set_style(style);
        *x += char_w.max(1);
    }
}

#[cfg(test)]
#[path = "sequences_rail_tests.rs"]
mod tests;

fn draw_arc_label(buf: &mut Buffer, area: Rect, arc: &Arc, ax: u16, arcs_w: u16, y: u16, style: Style) {
    let lx = ax + arcs_w;
    let mut x = lx;

    for ch in crate::ui::thread_card::fit(&arc.label, usize::from(area.right().saturating_sub(lx))).chars() {
        if x >= area.right() {
            break;
        }

        buf[(x, y)].set_symbol(&printable(ch)).set_style(style);
        x += ch.width().unwrap_or(1).max(1) as u16;
    }
}

/// CH as a cell's symbol, a control character blank: a cell goes to the terminal as is, a repo's label with it.
fn printable(ch: char) -> String {
    if ch.is_control() { " ".into() } else { ch.to_string() }
}

fn crossing_symbol(symbol: &str) -> &'static str {
    if symbol == "│" { "┼" } else { "─" }
}

fn rail_row_style(on: bool, focus: bool) -> Style {
    if on {
        if focus {
            theme::pill().add_modifier(Modifier::BOLD)
        } else {
            theme::panel().add_modifier(Modifier::BOLD)
        }
    } else {
        Style::default()
    }
}

fn clear_selected_row(buf: &mut Buffer, row_area: Rect, on: bool, base: Style) {
    if on {
        for x in row_area.x..row_area.right() {
            buf[(x, row_area.y)].set_symbol(" ").set_style(base);
        }
    }
}
