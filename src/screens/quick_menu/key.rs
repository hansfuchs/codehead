use super::{Action, KeyCode, KeyEvent, Menu};
use ratatui::crossterm::event::KeyModifiers;

impl Menu {
    pub(crate) fn key(&mut self, key: KeyEvent) -> Action {
        let count = self.items.len();

        match key.code {
            KeyCode::Esc | KeyCode::Left if self.child => return Action::Up,
            KeyCode::Esc | KeyCode::Tab | KeyCode::BackTab => return Action::Close,
            _ if crate::infra::config::is_quick_key(&key) => return Action::Close,
            KeyCode::Up | KeyCode::Char('k') => self.qcursor = self.qcursor.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.qcursor = (self.qcursor + 1).min(count - 1),
            KeyCode::PageUp | KeyCode::PageDown | KeyCode::Home | KeyCode::End => {
                let keys = crate::ui::list_nav::Keys::All;

                self.qcursor = crate::ui::list_nav::key(&key, self.qcursor, count, 5, keys).unwrap_or(self.qcursor);
            }
            KeyCode::Enter => return self.run_item(self.qcursor),
            // the code tab's swap: its row, as outside the menu
            _ if crate::features::code::tab_key(&key, 1).is_some() => return self.run_key("alt+1"),
            // a row's letter (its key column): that row
            KeyCode::Char(letter) if key.modifiers.difference(KeyModifiers::SHIFT).is_empty() => {
                return self.letter(letter);
            }
            _ => {}
        }

        Action::None
    }

    /// The row of LETTER runs.
    pub(crate) fn letter(&mut self, letter: char) -> Action {
        self.run_key(&letter.to_string())
    }

    /// The quick row whose key is NAME runs (0 such row: 0 action).
    fn run_key(&mut self, name: &str) -> Action {
        match self
            .items
            .iter()
            .position(|item| item.key == name && item.id != super::KEY_ROW)
        {
            Some(i) => self.run_item(i),
            None => Action::None,
        }
    }
}
