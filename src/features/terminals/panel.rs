//! Draws the terminals, side by side or above each other.

use super::title::Standing;
use super::{Hit, Pane, Place, layout};
use crate::domain::palette::pal;
use crate::domain::terminals::{self, Terminal, Terminals};
use crate::ui::terminal_grid::draw_grid;
use crate::ui::text_wrap::rows;
use crate::ui::theme;
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};

impl Pane {
    /// The panel; the cursor (where, its DECSCUSR shape) while a terminal has the keys.
    pub(crate) fn draw(&mut self, frame: &mut Frame, place: &Place) -> Option<(Position, u8)> {
        let panel = self.layout.panel;
        if panel.is_empty() {
            return None;
        }

        let buf = frame.buffer_mut();

        let (cursor, version) = if place.pending {
            self.draw_pending(buf);
            (None, 0)
        } else {
            terminals::with(place.dir, |all| (self.draw_tiles(buf, all), self.version(all)))
        };

        theme::fill(buf, panel, theme::section());
        self.dissolve.apply(frame, panel, version);

        cursor
    }

    /// Changes with the tiles shown: the new ones dissolve in.
    fn version(&self, all: &Terminals) -> u64 {
        let group = all.at(self.at(all)).map_or(0, |terminal| terminal.group << 4);

        group + self.tiles.first().map_or(0, |(number, _)| *number as u64)
    }

    fn draw_pending(&mut self, buf: &mut Buffer) {
        let (_, tile) = self.layout.tiles(1, 0)[0];
        let row = Rect { height: 1, ..tile };
        let text = layout::text(tile);
        let heading = " terminals ";

        theme::fill_over(buf, row, pal().surface1);
        buf.set_stringn(row.x, row.y, heading, usize::from(row.width), theme::bold());

        let lines = ["The thread's worktree is being made.", "Your shell starts in it."];

        for (y, line) in (text.y + 1..text.bottom()).zip(lines) {
            buf.set_stringn(text.x, y, line, usize::from(text.width), theme::muted());
        }

        self.draw_bar(buf, tile, heading.len() as u16, None);
    }

    /// The actions: under the tiles in the column, at the end of TILE's title (TAKEN columns of it) at the bottom.
    fn draw_bar(&mut self, buf: &mut Buffer, tile: Rect, taken: u16, all: Option<&Terminals>) {
        if self.layout.side {
            let row = self.layout.actions();

            self.draw_actions(buf, row, row.width, all);
            return;
        }

        let left = Rect {
            x: tile.x + taken,
            width: tile.width.saturating_sub(taken),
            height: 1,
            ..tile
        };

        self.draw_actions(buf, left, left.width.saturating_sub(2), all);
    }

    fn draw_tiles(&mut self, buf: &mut Buffer, all: &Terminals) -> Option<(Position, u8)> {
        let shown = self.at(all);
        let keys = self.keys && !self.floats();
        let tiles = self.tiles.clone();
        let hidden: Vec<usize> = all
            .group(shown)
            .into_iter()
            .filter(|number| tiles.iter().all(|(drawn, _)| drawn != number))
            .collect();
        let more_failed = hidden
            .iter()
            .any(|number| all.at(*number).is_some_and(Terminal::missed));

        let mut cursor = None;
        let mut taken = 0;

        for (terminal, tile) in tiles
            .iter()
            .filter_map(|(number, tile)| Some((all.at(*number)?, *tile)))
        {
            let current = terminal.number == shown;
            let standing = Standing {
                current,
                keys: keys && current,
                more: hidden.len() * usize::from(current),
                more_failed,
            };

            taken = self.draw_head(buf, Rect { height: 1, ..tile }, terminal, standing);
            let at = self.draw_terminal(buf, layout::text(tile), terminal, standing.keys);

            cursor = cursor.or(at);
        }

        if let Some((_, last)) = tiles.last() {
            self.draw_bar(buf, *last, taken, Some(all));
        }

        self.draw_separators(buf, &tiles);

        cursor
    }

    fn draw_head(&mut self, buf: &mut Buffer, row: Rect, terminal: &Terminal, standing: Standing) -> u16 {
        theme::fill_over(buf, row, pal().surface1);

        let taken = self.draw_title(buf, row, terminal, standing);

        if self.layout.side && standing.keys {
            self.draw_way_back(buf, row, taken);
        }

        taken
    }

    fn draw_separators(&self, buf: &mut Buffer, tiles: &[(usize, Rect)]) {
        if self.layout.side {
            return;
        }

        for (_, tile) in tiles.iter().skip(1) {
            let line = Rect {
                x: tile.x - 1,
                width: 1,
                ..*tile
            };

            line.positions()
                .for_each(|at| buf.set_string(at.x, at.y, "│", theme::fg(pal().surface1)));
        }
    }

    /// TERMINAL's screen in AREA, or why it did not start; the cursor when it has the KEYS.
    fn draw_terminal(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        terminal: &Terminal,
        keys: bool,
    ) -> Option<(Position, u8)> {
        if let Some(failure) = &terminal.failure {
            self.draw_failure(buf, area, terminal.number, failure);
            return None;
        }

        let pty = terminal.pty.as_ref()?;
        let at = draw_grid(&pty.term.lock(), buf, area)?;

        if keys {
            return Some((at, pty.cursor_shape()));
        }

        buf[at].set_bg(pal().overlay0);

        None
    }

    fn draw_failure(&mut self, buf: &mut Buffer, area: Rect, number: usize, failure: &str) {
        let lines = failure.lines().flat_map(|line| rows(line, usize::from(area.width)));
        let mut y = area.y + 1;

        for line in lines.take(usize::from(area.height.saturating_sub(4))) {
            buf.set_stringn(area.x, y, line, usize::from(area.width), theme::fg(pal().error()));
            y += 1;
        }

        let hint = Rect {
            y: y + 1,
            height: 1,
            ..area
        };

        if hint.y < area.bottom() {
            let line = ratatui::text::Line::from(theme::hints("enter: try again"));

            buf.set_line(hint.x, hint.y, &line, hint.width);
            self.hits.push((hint, Hit::Again(number)));
        }
    }
}
