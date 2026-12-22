//! The end question over the pane, and the terminals as the menu lists them.

use super::title::{short, state_mark};
use super::{Hit, Pane, Place};
use crate::domain::terminals::{self, State, Terminal, Terminals};
use crate::ui::float::{draw_float, fade};
use crate::ui::theme;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use unicode_width::UnicodeWidthStr;

const WIDTH: u16 = 48;
const QUESTION_ROWS: u16 = 5;

/// A terminal as a row of the menu.
pub(crate) struct Listed {
    pub number: usize,
    /// Which part of its group's bracket is left of it.
    pub bracket: &'static str,
    /// In the group on the screen.
    pub near: bool,
    pub name: String,
    pub state: String,
    pub style: Style,
}

impl Pane {
    /// Over the drawn code tab BODY, which fades behind them.
    pub(crate) fn draw_floats(&mut self, buf: &mut Buffer, place: &Place) {
        let Some(number) = self.ending else {
            return;
        };

        self.fade_others(buf);
        self.hits.clear();

        terminals::with(place.dir, |all| self.draw_question(buf, all, number));
    }

    /// The terminals the float is about stay bright.
    fn fade_others(&self, buf: &mut Buffer) {
        let (body, panel) = (self.body, self.layout.panel);

        if self.layout.side {
            let left = Rect {
                width: panel.x - body.x,
                ..body
            };

            fade(buf, left);
            fade(buf, self.layout.chat);
            return;
        }

        let above = Rect {
            height: panel.y.saturating_sub(body.y),
            ..body
        };

        fade(buf, above);
    }

    /// WIDTH x HEIGHT beside the column, or over the panel at the bottom.
    fn float_area(&self, height: u16, side_y: u16) -> Rect {
        let panel = self.layout.panel;
        let edge = if self.layout.side { panel.x } else { self.body.right() };
        let width = WIDTH.min(edge.saturating_sub(3));

        let area = if self.layout.side {
            Rect::new(panel.x - width - 1, side_y, width, height)
        } else {
            let y = panel.y.saturating_sub(height + 1).max(self.body.y + 1);

            Rect::new(self.body.x + 2, y, width, height)
        };

        area.intersection(self.body)
    }

    /// Every terminal, its name and state in ROOM columns.
    pub(crate) fn list(&self, place: &Place, room: usize) -> Vec<Listed> {
        if place.pending {
            return Vec::new();
        }

        terminals::with(place.dir, |all| {
            let shown = all.group(self.at(all));

            all.all
                .iter()
                .map(|terminal| listed(terminal, &all.group(terminal.number), &shown, room))
                .collect()
        })
    }

    fn draw_question(&mut self, buf: &mut Buffer, all: &Terminals, number: usize) {
        let Some(terminal) = all.at(number) else {
            return;
        };

        let tile_y = self
            .tiles
            .iter()
            .find(|(drawn, _)| *drawn == number)
            .map_or(self.body.y, |(_, tile)| tile.y);
        let area = self.float_area(QUESTION_ROWS, tile_y);
        let room = area.width.saturating_sub(4);

        draw_float(buf, area, &format!("end terminal {number}"));
        self.hits.push((area, Hit::Float));

        if area.height < QUESTION_ROWS {
            return;
        }

        let words = " still runs.";
        let name = terminal.running().unwrap_or_else(|| terminal.name().to_string());
        let name = short(&name, usize::from(room).saturating_sub(words.len()));
        let y = area.y + 3;

        buf.set_stringn(
            area.x + 2,
            area.y + 1,
            format!("{name}{words}"),
            usize::from(room),
            theme::bold(),
        );

        let (pill_end, _) = buf.set_stringn(area.x + 2, y, " enter ", usize::from(room), theme::pill());
        let (end, _) = buf.set_stringn(pill_end, y, " end it", 7, theme::text());

        self.hits
            .push((Rect::new(area.x + 2, y, end - area.x - 2, 1), Hit::EndIt));

        let (key_end, _) = buf.set_stringn(end + 3, y, "esc", 3, theme::accent());
        let (keep_end, _) = buf.set_stringn(key_end, y, " keep it", 8, theme::muted());

        self.hits
            .push((Rect::new(end + 3, y, keep_end - end - 3, 1), Hit::KeepIt));
    }
}

fn listed(terminal: &Terminal, group: &[usize], shown: &[usize], room: usize) -> Listed {
    let number = terminal.number;
    let at = group.iter().position(|tile| *tile == number).unwrap_or(0);

    let bracket = match (at, group.len()) {
        (_, 1) => " ",
        (0, _) => "┌",
        (at, len) if at + 1 == len => "└",
        _ => "│",
    };

    let (mark, style) = state_mark(&terminal.state()).unwrap_or_default();

    let state = match terminal.state() {
        State::Runs => format!("{mark} running"),
        State::NoStart => "no start".to_string(),
        _ => mark,
    };

    Listed {
        number,
        bracket,
        near: shown.contains(&number),
        name: short(terminal.name(), room.saturating_sub(state.width() + 1)),
        state,
        style,
    }
}
