//! The settings on the screen: the rail left, right of it a top line (the search, what changed)
//! and the picked section.

use crate::ui::filter_row;
use ratatui::Frame;
use ratatui::layout::Rect;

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
    /// The part of AREA the picked section draws in: right of the rail, below the search box.
    pub(crate) fn content(&self, area: Rect) -> Rect {
        let left = (rail_width(area) + GAP).min(area.width);

        let top = if self.own_search() {
            0
        } else {
            filter_row::HEIGHT.min(area.height)
        };

        Rect {
            x: area.x + left,
            y: area.y + top,
            width: area.width - left,
            height: area.height - top,
        }
    }

    /// The picked section draws a search box of its own in the place of the settings' one.
    fn own_search(&self) -> bool {
        self.search.is_none() && matches!(self.sub, Sub::Mcp | Sub::Sequences | Sub::Agents)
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
        let body = self.content(area);

        self.draw_rail(frame, rail, active);

        if !self.own_search() {
            let top = Rect {
                y: area.y,
                height: filter_row::HEIGHT,
                ..body
            };

            self.draw_top(frame, theme::outdent(top));
        }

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
            Sub::Sequences | Sub::Agents => {}
        }
    }

    /// The search box: its count, while closed the settings off their default and the file of the
    /// open form.
    fn draw_top(&self, frame: &mut Frame, area: Rect) {
        let hint = format!("ctrl+f: search{}", self.missing());
        let query = self.search.as_ref().map(|search| search.query.as_str());
        let title = "search → settings".width() + usize::from(GAP) + 2;

        let count = match &self.search {
            Some(search) => filter_row::count(&search.query, search.results.len(), self.searched()),
            None => self.top_right(usize::from(area.width).saturating_sub(title)),
        };

        let look = filter_row::Look {
            place: "settings",
            focused: query.is_some(),
            hint: &hint,
            matches: "label, key, help or option",
            count: &count,
        };

        filter_row::draw_text(frame, area, query.unwrap_or_default(), &look);
    }

    /// The right of the box's title in ROOM columns: the changed settings, the file. A long path:
    /// the count alone.
    fn top_right(&self, room: usize) -> String {
        let Some(form) = self.open_form() else {
            return String::new();
        };

        let changed = format!("{} not default", form.changed());
        let long = format!("{changed} · {}", form.path.display());

        if long.width() <= room { long } else { changed }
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
