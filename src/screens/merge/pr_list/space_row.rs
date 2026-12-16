//! The row `space` over the filter lines: the owner's codehead spaces, only with 1+ space. A PR
//! belongs to the space that lists its GitHub owner. ←→ step the session's pick
//! (`ui::space_filter`, shared with the threads and agents tabs); ↓ the 1st filter line.

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Position, Rect};

use super::PrList;
use crate::domain::spaces;
use crate::infra::gh::Item;
use crate::ui::space_filter;

/// The row's state: the spaces it shows, its focus.
#[derive(Default)]
pub(super) struct SpaceRow {
    /// The owner's codehead spaces.
    pub(super) spaces: Vec<spaces::Space>,
    /// The row has the keys.
    pub(super) focus: bool,
    /// Last draw.
    pills: space_filter::Pills,
}

impl PrList {
    /// The row shows: 1+ space.
    pub(super) fn has_spaces(&self) -> bool {
        !self.space_row.spaces.is_empty()
    }

    /// The space of ITEM: the one that lists the owner of its URL.
    pub(super) fn space_of(&self, item: &Item) -> Option<&str> {
        spaces::of_remote(&self.space_row.spaces, &item.url).map(|space| space.id.as_str())
    }

    /// ITEM passes the session's pick (0 spaces: every PR).
    pub(super) fn in_space(&self, item: &Item) -> bool {
        space_filter::passes(
            space_filter::pick_in(&self.space_row.spaces, false).as_deref(),
            self.space_of(item),
        )
    }

    fn space_choices(&self) -> Vec<space_filter::Choice> {
        let items: Vec<Option<&str>> = self
            .entries
            .iter()
            .filter(|entry| self.bar.picked.keeps(&entry.item, &self.meta))
            .map(|entry| self.space_of(&entry.item))
            .collect();

        space_filter::choices(&self.space_row.spaces, &items, false)
    }

    /// ↑ from the 1st filter line: the space row (0 spaces: the host's tabs).
    pub(super) fn up_from_filters(&mut self) -> bool {
        if !self.has_spaces() || self.space_row.focus {
            return false;
        }

        self.bar.line = None;
        self.space_row.focus = true;

        true
    }

    /// A key on the space row: ↓ / enter the 1st filter line, ←→ the pick.
    pub(super) fn space_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Enter => {
                self.space_row.focus = false;
                self.bar.line = Some(0);
            }
            KeyCode::Left | KeyCode::Right | KeyCode::Char('h' | 'l') => {
                space_filter::step(&self.space_choices(), space_filter::direction(key.code));
                self.cursor = 0;
                self.offset = 0;
            }
            _ => {}
        }
    }

    /// A click at AT on a space: the pick, the row has the keys. True: a space was hit.
    pub(super) fn space_click(&mut self, at: Position) -> bool {
        if !self.has_spaces() || !self.space_row.pills.click(at) {
            return false;
        }

        self.space_row.focus = true;
        self.bar.line = None;
        self.cursor = 0;
        self.offset = 0;

        true
    }

    pub(super) fn draw_space_row(&mut self, frame: &mut Frame, row: Rect, focused: bool) {
        let choices = self.space_choices();

        self.space_row.pills = space_filter::draw(frame.buffer_mut(), row, &choices, focused && self.space_row.focus);
    }
}

#[cfg(test)]
#[path = "merge_pr_list_space_tests.rs"]
pub(crate) mod tests;
