//! Draws a terminal's grid into ratatui's buffer; the 16 named colors stay indexed: the terminal's palette.

use alacritty_terminal::Term;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color as AnsiColor, CursorShape, NamedColor, Rgb};
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};

/// TERM's screen (scrolled back: those lines) into AREA of BUF; the cursor's position when it shows.
pub(crate) fn draw_grid<T: alacritty_terminal::event::EventListener>(
    term: &Term<T>,
    buf: &mut Buffer,
    area: Rect,
) -> Option<Position> {
    let grid = term.grid();
    let colors = term.colors();
    let rows = grid.screen_lines().min(usize::from(area.height));
    let columns = grid.columns().min(usize::from(area.width));

    let content = term.renderable_content();
    let offset = content.display_offset as i32;

    let cells = (0..rows).flat_map(|row| (0..columns).map(move |column| (row, column)));

    for (row, column) in cells {
        let Some(target) = buf.cell_mut((area.x + column as u16, area.y + row as u16)) else {
            continue;
        };

        let at = Point::new(Line(row as i32 - offset), Column(column));

        paint(target, &grid[at], colors);

        if content.selection.is_some_and(|range| range.contains(at)) {
            target.modifier.toggle(Modifier::REVERSED);
        }
    }

    let Point { line, column } = content.cursor.point;
    let shown = content.cursor.shape != CursorShape::Hidden && offset == 0;

    (shown && (line.0 as usize) < rows && column.0 < columns)
        .then(|| Position::new(area.x + column.0 as u16, area.y + line.0 as u16))
}

/// The first COLUMNS cells of ROW of TERM's screen.
pub(crate) fn row_cells<T>(term: &Term<T>, row: usize, columns: u16) -> Vec<ratatui::buffer::Cell> {
    let line = &term.grid()[Line(row as i32)];

    (0..usize::from(columns))
        .map(|column| {
            let mut cell = ratatui::buffer::Cell::default();

            paint(&mut cell, &line[Column(column)], term.colors());
            cell
        })
        .collect()
}

fn paint(target: &mut ratatui::buffer::Cell, cell: &Cell, colors: &Colors) {
    // the 2nd column of a wide char: ratatui's diff skips it after the wide one
    if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
        target.reset();
        return;
    }

    // a tab is kept in its 1st cell: sent on, it would move the real cursor
    let mut symbol = String::from(if cell.c.is_control() { ' ' } else { cell.c });

    symbol.extend(cell.zerowidth().unwrap_or_default());
    target.set_symbol(&symbol);
    target.set_style(style(cell, colors));
}

fn style(cell: &Cell, colors: &Colors) -> Style {
    let modifiers = [
        (Flags::BOLD, Modifier::BOLD),
        (Flags::ITALIC, Modifier::ITALIC),
        (Flags::DIM, Modifier::DIM),
        // shortcut: every underline kind draws as a plain one, as ratatui has only 1, upgrade once it gets the kinds
        (Flags::ALL_UNDERLINES, Modifier::UNDERLINED),
        (Flags::INVERSE, Modifier::REVERSED),
        (Flags::STRIKEOUT, Modifier::CROSSED_OUT),
        (Flags::HIDDEN, Modifier::HIDDEN),
    ]
    .iter()
    .filter(|(flag, _)| cell.flags.intersects(*flag))
    .fold(Modifier::empty(), |all, (_, modifier)| all | *modifier);

    let style = Style::new()
        .fg(color(cell.fg, colors))
        .bg(color(cell.bg, colors))
        .add_modifier(modifiers);

    match cell.underline_color() {
        Some(underline) => style.underline_color(color(underline, colors)),
        None => style,
    }
}

/// A cell color: the program's own palette entry (OSC 4 / 10 / 11) first, else the terminal's.
fn color(color: AnsiColor, colors: &Colors) -> Color {
    match color {
        AnsiColor::Spec(rgb) => rgb_color(rgb),
        AnsiColor::Indexed(index) => colors[usize::from(index)].map_or(Color::Indexed(index), rgb_color),
        AnsiColor::Named(named) => colors[named].map_or_else(|| named_color(named), rgb_color),
    }
}

fn rgb_color(rgb: Rgb) -> Color {
    Color::Rgb(rgb.r, rgb.g, rgb.b)
}

/// A named color: 0-15 and the default fg / bg as the terminal's, dim ones as the plain ones (the DIM flag dims).
fn named_color(named: NamedColor) -> Color {
    let index = named as usize;

    match index {
        0..16 => Color::Indexed(index as u8),
        _ if (NamedColor::DimBlack as usize..=NamedColor::DimWhite as usize).contains(&index) => {
            Color::Indexed((index - NamedColor::DimBlack as usize) as u8)
        }
        _ => Color::Reset,
    }
}

#[cfg(test)]
#[path = "terminal_grid_tests.rs"]
mod tests;
