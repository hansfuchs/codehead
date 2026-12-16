//! The row `space` of the thread list (threads sidebar, the thread sidebar): above the
//! status tabs, only with 1+ space. ←→ step the session's pick (`ui::space_filter`).

use super::{Focus, Frame, KeyCode, KeyEvent, Mode, Out, Rect, ThreadList};
use crate::ui::space_filter;

impl ThreadList {
    /// The row shows: 1+ space, a view of cards.
    pub(crate) fn has_spaces(&self) -> bool {
        !self.spaces.is_empty() && self.view.cards()
    }

    /// The pick the cards pass (None: all; 0 spaces: all).
    pub(super) fn space_pick(&self) -> Option<String> {
        space_filter::pick_in(&self.spaces, false)
    }

    fn space_choices(&self) -> Vec<space_filter::Choice> {
        let items: Vec<Option<&str>> = self
            .base_of_all_spaces()
            .into_iter()
            .map(|i| self.cards[i].space.as_deref())
            .collect();

        space_filter::choices(&self.spaces, &items, false)
    }

    /// ↑ from the 1st card / the status tabs: the next row up.
    pub(super) fn above_list(&self) -> Focus {
        match (self.has_stats(), self.has_spaces()) {
            (true, _) => Focus::Status,
            (false, true) => Focus::Space,
            (false, false) => Focus::Views,
        }
    }

    /// ↓ from the view tabs: the next row down.
    pub(super) fn below_views(&self) -> Focus {
        match (self.has_spaces(), self.has_stats()) {
            (true, _) => Focus::Space,
            (false, true) => Focus::Status,
            (false, false) => Focus::List,
        }
    }

    pub(super) fn space_key(&mut self, key: KeyEvent, ctrl: bool) -> Out {
        match key.code {
            KeyCode::Up => self.focus = Focus::Views,
            KeyCode::Down if self.has_stats() => self.focus = Focus::Status,
            KeyCode::Down | KeyCode::Enter => self.focus = Focus::List,
            KeyCode::Left | KeyCode::Right => {
                space_filter::step(&self.space_choices(), space_filter::direction(key.code));
                self.cursor = 0;
                self.offset = 0;
            }
            KeyCode::Char(_) if self.mode == Mode::Switch && !ctrl => {
                self.focus = Focus::List;
                self.type_filter(key);
            }
            _ => return Out::Pass,
        }

        Out::None
    }

    pub(super) fn draw_space_row(&mut self, frame: &mut Frame, row: Rect) {
        let choices = self.space_choices();

        self.hit_regions.spaces = space_filter::draw(frame.buffer_mut(), row, &choices, self.focus == Focus::Space);
    }
}

#[cfg(test)]
#[path = "thread_list_space_tests.rs"]
mod tests;
