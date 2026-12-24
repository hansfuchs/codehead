use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::Action;
use super::form::Form;
use super::kinds::Kind;
use super::page::{Page, text_input};
use crate::ui::paths::Paths;
use crate::ui::textarea::TextArea;

impl Form {
    /// A key of the form. Header: the keys leave it (↑ on the 1st row, ←).
    pub(crate) fn key(&mut self, key: KeyEvent) -> Action {
        if self.page.is_some() {
            self.page_key(key);
            return Action::None;
        }

        if self.edit.is_some() {
            self.edit_key(key);
            return Action::None;
        }

        if key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER) {
            self.command_key(key);
            return Action::None;
        }

        self.row_key(key)
    }

    /// An input is open: esc closes it, letters are text.
    pub(crate) fn typing(&self) -> bool {
        self.edit.is_some() || self.page.as_ref().is_some_and(Page::typing)
    }

    /// The open input of a path, with its suggestions.
    pub(super) fn path_input(&mut self) -> Option<(&mut Paths, &mut TextArea)> {
        let kind = self.kind();

        if matches!(kind, Kind::Path) {
            return self.edit.as_mut().map(|input| (&mut self.paths, input));
        }

        if !kind.entries().is_some_and(|entries| entries.paths) {
            return None;
        }

        let Some(Page::Listing(listing)) = &mut self.page else {
            return None;
        };

        let input = listing.input.as_mut()?;
        let last = input.fields.len() - 1;
        if input.part != last {
            return None;
        }

        Some((&mut self.paths, input.fields.last_mut()?))
    }

    /// A key for the path suggestions of the open input. True: used.
    pub(crate) fn suggestions_key(&mut self, key: KeyEvent) -> bool {
        self.path_input().is_some_and(|(paths, input)| paths.key(key, input))
    }

    fn row_key(&mut self, key: KeyEvent) -> Action {
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => return self.step(-1),
            KeyCode::Down | KeyCode::Char('j') => return self.step(1),
            KeyCode::PageUp => return self.step(-5),
            KeyCode::PageDown => return self.step(5),
            KeyCode::Left | KeyCode::Char('h') => return Action::Header,
            KeyCode::Char(' ') if matches!(self.kind(), Kind::Choice(_)) => self.cycle(),
            KeyCode::Enter | KeyCode::Char(' ') => self.activate(),
            KeyCode::Char('m') => {
                self.changed_only = !self.changed_only;
                self.section = self.section_of(self.focus);
                self.offset = 0;
                self.focus_input();
            }
            _ => {}
        }

        Action::None
    }

    /// The focus BY rows on. Header: ↑ past the 1st row.
    fn step(&mut self, by: isize) -> Action {
        let visible = self.visible();
        let at = visible.iter().position(|&i| i == self.focus).unwrap_or(0) as isize;
        if at + by < 0 && by == -1 {
            return Action::Header;
        }

        let to = (at + by).clamp(0, visible.len().saturating_sub(1) as isize) as usize;

        self.focus = visible.get(to).copied().unwrap_or(self.focus);

        Action::None
    }

    /// Enter on the focused row: its input, or its page.
    pub(super) fn activate(&mut self) {
        // "changed only" with 0 changed settings: no row to open
        if !self.visible().contains(&self.focus) {
            return;
        }

        if self.kind().pages() {
            self.open_page();
            return;
        }

        self.paths.reset_input();
        self.edit = Some(text_input(&self.values[self.focus], &self.default_of(self.focus)));
    }

    fn command_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('r' | 'R') => self.read_again(),
            // a list: its entries go 1 by 1 (d d on its page), never all with 1 key
            KeyCode::Char('d' | 'D') if self.kind().entries().is_none() && !self.specs.is_empty() => {
                self.set(self.focus, "");
                self.focus_input();
            }
            _ => {}
        }
    }

    fn edit_key(&mut self, key: KeyEvent) {
        if self.suggestions_key(key) {
            return;
        }

        let chord = matches!(self.kind(), Kind::Key).then(|| chord(&key)).flatten();
        let Some(input) = &mut self.edit else { return };

        match key.code {
            KeyCode::Esc => self.edit = None,
            KeyCode::Enter => self.apply_edit(),
            _ => match chord {
                Some(pressed) => input.set_text(&pressed),
                None => {
                    input.key(key);
                }
            },
        }
    }
}

impl Form {
    /// The text of the open input → the setting. Invalid: the input stays, the error shows.
    fn apply_edit(&mut self) {
        let Some(text) = self.edit.as_ref().map(TextArea::text) else {
            return;
        };

        if self.set(self.focus, &text) {
            self.edit = None;
        }
    }
}

/// KEY as a key setting holds it: `F7`, `ctrl+p`, `alt+m`. None: a plain key (text).
fn chord(key: &KeyEvent) -> Option<String> {
    let name = if key.modifiers.contains(KeyModifiers::CONTROL) {
        "ctrl"
    } else if key.modifiers.contains(KeyModifiers::ALT) {
        "alt"
    } else {
        ""
    };

    match key.code {
        KeyCode::F(number) => Some(format!("F{number}")),
        KeyCode::Char(letter) if !name.is_empty() => Some(format!("{name}+{}", letter.to_ascii_lowercase())),
        _ => None,
    }
}

#[cfg(test)]
#[path = "settings_form_key_tests.rs"]
mod tests;
