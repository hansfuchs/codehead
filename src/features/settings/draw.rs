//! The settings on the screen: the rail left, right of it a top line (the search, what changed)
//! and the picked section.

use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::{Settings, Sub};
use crate::ui::theme;
use unicode_width::UnicodeWidthStr;

const RAIL: u16 = 20;
const NARROW_RAIL: u16 = 16;
const GAP: u16 = 2;

fn rail_width(area: Rect) -> u16 {
    if area.width < 80 { NARROW_RAIL } else { RAIL }
}

impl Settings {
    /// The part of AREA the picked section draws in: right of the rail, below the top line.
    pub(crate) fn content(area: Rect) -> Rect {
        let left = (rail_width(area) + GAP).min(area.width);

        Rect {
            x: area.x + left,
            y: area.y + 2.min(area.height),
            width: area.width - left,
            height: area.height.saturating_sub(2),
        }
    }

    pub(crate) fn draw(&mut self, frame: &mut Frame, area: Rect, active: bool) {
        self.rail_hits.clear();

        if area.height < 6 || area.width < 40 {
            return;
        }

        let rail = Rect {
            width: rail_width(area),
            ..area
        };
        let body = Self::content(area);

        self.draw_rail(frame, rail, active);
        self.draw_top(
            frame,
            Rect {
                y: area.y,
                height: 1,
                ..body
            },
        );

        if self.search.is_some() {
            self.draw_search(frame, body);
            return;
        }

        let inner = active && !self.rail;

        match self.sub {
            Sub::Spaces => self.spaces.draw(frame, body, inner),
            Sub::Codehead => self.form.draw(frame, body, inner),
            Sub::Harnesses => self.harness.draw(frame, body, inner),
            Sub::Mcp => self.mcp.draw(frame, body, inner),
            Sub::Shortcuts => self.shortcuts.draw(frame, body, inner),
            Sub::Trackers => self.trackers.draw(frame, body, inner),
            Sub::Flows | Sub::Agents => {}
        }
    }

    /// The top line: the search (its key while closed), right of it the settings off
    /// their default and the file of the open form.
    fn draw_top(&self, frame: &mut Frame, row: Rect) {
        let hint = format!("ctrl+f: search settings{}", self.missing());

        // the list of missing harnesses gives way to the count
        let kept = hint.width().min(40) + usize::from(GAP);
        let right = self.top_right(usize::from(row.width).saturating_sub(kept));
        let taken = right.as_ref().map_or(0, |line| line.width() as u16 + GAP);

        let room = Rect {
            width: row.width.saturating_sub(taken),
            ..row
        };

        if let Some(search) = &self.search {
            crate::ui::filter_row::draw_text(frame, room, &search.query, true, "", "");
        } else {
            let left = Line::from(vec![
                Span::styled("ctrl+f", theme::text()),
                Span::styled(
                    crate::ui::thread_card::fit(&hint["ctrl+f".len()..], usize::from(room.width).saturating_sub(6)),
                    theme::muted(),
                ),
            ]);

            frame.render_widget(Paragraph::new(left), room);
        }

        if let Some(line) = right {
            frame.render_widget(Paragraph::new(line).alignment(Alignment::Right), row);
        }
    }

    /// The right of the top line in ROOM columns: the changed settings, the file. A long path:
    /// the count alone.
    fn top_right(&self, room: usize) -> Option<Line<'static>> {
        let form = self.open_form().filter(|_| self.search.is_none())?;
        let changed = form.changed();

        let count = Span::styled(
            format!("{changed} not default"),
            if changed > 0 { theme::accent() } else { theme::muted() },
        );
        let path = Span::styled(format!(" · {}", form.path.display()), theme::muted());
        if count.width() + path.width() <= room {
            return Some(Line::from(vec![count, path]));
        }

        (count.width() <= room).then(|| Line::from(count))
    }

    /// The harnesses: the ones not on PATH.
    fn missing(&self) -> String {
        if self.sub != Sub::Harnesses {
            return String::new();
        }

        let missing = super::harness_tab::missing();
        if missing.is_empty() {
            return String::new();
        }

        let names: Vec<&str> = missing.iter().map(|harness| harness.0).collect();

        format!(" · not installed: {}", names.join(", "))
    }
}

#[cfg(test)]
#[path = "settings_draw_tests.rs"]
mod tests;
