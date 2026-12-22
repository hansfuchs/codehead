//! The title row of a tile, and the actions beside or under the tiles.

use super::actions::Act;
use super::layout::has_column;
use super::{Hit, Pane};
use crate::domain::palette::{pal, tint};
use crate::domain::terminals::{State, Terminal, Terminals};
use crate::infra::config;
use crate::ui::theme;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use unicode_width::UnicodeWidthStr;

/// How a tile stands among the others.
#[derive(Clone, Copy)]
pub(super) struct Standing {
    pub current: bool,
    pub keys: bool,
    /// Tiles of its group without room.
    pub more: usize,
    pub more_failed: bool,
}

pub(super) fn state_mark(state: &State) -> Option<(String, Style)> {
    match state {
        State::Idle => None,
        State::Runs => Some(("◐".to_string(), theme::fg(pal().progress()))),
        State::Failed(code) => Some((format!("✕ {code}"), theme::fg(pal().error()))),
        State::NoStart => Some(("✕ no start".to_string(), theme::fg(pal().error()))),
    }
}

/// TEXT in at most WIDTH columns, a longer one with `…`.
pub(super) fn short(text: &str, width: usize) -> String {
    crate::ui::text_wrap::rows_max(text, width, 1).pop().unwrap_or_default()
}

/// An action's word, darker while it has no room.
pub(super) fn word_style(no_room: bool) -> Style {
    if no_room {
        theme::fg(pal().overlay0)
    } else {
        theme::muted()
    }
}

impl Pane {
    /// TERMINAL's title in ROW; how many columns it took.
    pub(super) fn draw_title(&mut self, buf: &mut Buffer, row: Rect, terminal: &Terminal, standing: Standing) -> u16 {
        let palette = pal();
        let mark = state_mark(&terminal.state());
        let mark_width = mark.as_ref().map_or(0, |(text, _)| text.width() + 1);
        let arrow = if standing.current { "⌄ " } else { "" };
        let room = usize::from(row.width).saturating_sub(mark_width + 4 + arrow.width());
        let name = format!(" {} {} {arrow}", terminal.number, short(terminal.name(), room));

        let style = match (standing.current, standing.keys) {
            (true, true) => theme::text().add_modifier(Modifier::BOLD),
            (true, false) => theme::accent_bold(),
            _ => theme::muted(),
        };

        let (named, _) = buf.set_stringn(row.x, row.y, &name, usize::from(row.width), style);
        let title = Rect {
            width: named - row.x,
            ..row
        };

        self.hits.push((
            title,
            if standing.current {
                Hit::Pick
            } else {
                Hit::Go(terminal.number)
            },
        ));

        let mut end = named;

        if let Some((text, style)) = mark {
            let style = style.add_modifier(Modifier::BOLD);

            (end, _) = buf.set_stringn(
                named,
                row.y,
                format!("{text} "),
                usize::from(row.right() - named),
                style,
            );
        }

        // red on the accent's tint is hard to read: the tint ends before a failure
        let failed = matches!(terminal.state(), State::Failed(_) | State::NoStart);

        let tint_end = if failed { named } else { end };

        if standing.current && standing.keys {
            let tinted = Rect {
                width: tint_end - row.x,
                ..row
            };

            theme::fill_over(buf, tinted, tint(palette.accent, palette.surface1, 0.35));
        }

        if standing.more > 0 {
            end = self.draw_more(buf, row, end, standing);
        }

        end - row.x
    }

    fn draw_more(&mut self, buf: &mut Buffer, row: Rect, x: u16, standing: Standing) -> u16 {
        let room = usize::from(row.right() - x);
        let (mut end, _) = buf.set_stringn(x, row.y, format!(" {} more ", standing.more), room, theme::muted());

        if standing.more_failed {
            let room = usize::from(row.right() - end);

            (end, _) = buf.set_stringn(end, row.y, "✕ ", room, theme::fg(pal().error()));
        }

        let more = Rect {
            x,
            width: end - x,
            ..row
        };

        self.hits.push((more, Hit::Pick));

        end
    }

    /// The way back to the editor at the right of the title, when ROW has room beside the TAKEN columns.
    pub(super) fn draw_way_back(&mut self, buf: &mut Buffer, row: Rect, taken: u16) {
        let hint = format!("{}: back to your file ", config::terminal_key().label);
        let width = hint.width() as u16;
        if row.width < taken + width + 1 {
            return;
        }

        let area = Rect {
            x: row.right() - width,
            width,
            ..row
        };

        buf.set_line(area.x, area.y, &ratatui::text::Line::from(theme::hints(&hint)), width);
        self.hits.push((area, Hit::Editor));
    }

    fn actions(&self, pending: bool) -> Vec<(&'static str, &'static str, Act)> {
        let side = self.layout.side;
        let tile = if side { "÷" } else { "¦" };
        let mut actions = Vec::new();

        if !pending {
            actions.extend([
                ("+", "new", Act::New),
                (tile, "tile", Act::Tile),
                ("×", "end", Act::End),
            ]);
        }

        if side {
            actions.push(("▂", "below", Act::Move));
        } else if has_column(self.body.width) {
            actions.push(("▐", "right", Act::Move));
        }

        actions.push((if side { "▸" } else { "▾" }, "hide", Act::Hide));

        actions
    }

    /// The actions at the end of ROW, with their words if ROOM columns hold them; at its start in the column.
    pub(super) fn draw_actions(&mut self, buf: &mut Buffer, row: Rect, room: u16, all: Option<&Terminals>) {
        let actions = self.actions(all.is_none());

        let width = |labels: &[String]| labels.iter().map(|label| label.width() as u16).sum::<u16>();

        let full: Vec<String> = actions
            .iter()
            .map(|(icon, word, _)| format!(" {icon} {word} "))
            .collect();

        let labels = if width(&full) <= room {
            full
        } else {
            actions.iter().map(|(icon, ..)| format!(" {icon} ")).collect()
        };

        let mut x = if self.layout.side {
            row.x
        } else {
            row.right().saturating_sub(width(&labels)).max(row.x)
        };

        for (label, (_, _, act)) in labels.iter().zip(&actions) {
            let no_room = *act == Act::Tile && all.is_some_and(|all| !self.has_room(all));
            let (end, _) = buf.set_stringn(x, row.y, label, usize::from(row.right() - x), word_style(no_room));
            let area = Rect {
                x,
                width: end - x,
                height: 1,
                ..row
            };

            self.hits.push((area, Hit::Do(*act)));
            x = end;
        }
    }
}
