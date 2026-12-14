use super::{Action, KeyCode, KeyEvent, Menu};
use ratatui::crossterm::event::KeyModifiers;

impl Menu {
    pub(crate) fn key(&mut self, key: KeyEvent) -> Action {
        let count = self.items.len();

        match key.code {
            KeyCode::Esc | KeyCode::Tab | KeyCode::BackTab => return Action::Close,
            _ if crate::infra::config::quick_key().matches(&key) => return Action::Close,
            KeyCode::Up | KeyCode::Char('k') => self.qcursor = self.qcursor.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.qcursor = (self.qcursor + 1).min(count - 1),
            KeyCode::PageUp | KeyCode::PageDown | KeyCode::Home | KeyCode::End => {
                let keys = crate::ui::list_nav::Keys::All;

                self.qcursor = crate::ui::list_nav::key(&key, self.qcursor, count, 5, keys).unwrap_or(self.qcursor);
            }
            KeyCode::Enter => return self.run_item(self.qcursor),
            // a row's letter (its key column): that row
            KeyCode::Char(letter) if key.modifiers.difference(KeyModifiers::SHIFT).is_empty() => {
                return self.run_letter(letter);
            }
            _ => {}
        }

        Action::None
    }

    /// The quick row whose key is LETTER runs (0 such row: 0 action).
    fn run_letter(&mut self, letter: char) -> Action {
        let name = letter.to_string();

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
