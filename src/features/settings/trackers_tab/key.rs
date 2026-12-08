use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Position;

use super::{Row, TrackersTab, text_index};

impl TrackersTab {
    /// A key of the tab. false: ↑ from the 1st row, the settings' bar takes the keys.
    pub(crate) fn key(&mut self, key: KeyEvent) -> bool {
        if self.editing {
            self.edit_key(key);
            return true;
        }

        let last = self.rows().len() - 1;

        match key.code {
            KeyCode::Up | KeyCode::Char('k') | KeyCode::BackTab if self.cursor == 0 => return false,
            KeyCode::Up | KeyCode::Char('k') | KeyCode::BackTab => self.cursor -= 1,
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => self.cursor = (self.cursor + 1).min(last),
            KeyCode::Left | KeyCode::Char('h') => self.change(false),
            KeyCode::Right | KeyCode::Char('l') => self.change(true),
            KeyCode::Enter | KeyCode::Char(' ') => self.activate(),
            _ => {}
        }

        true
    }

    /// A click: the row under it focused and changed (kind, status) or opened for edit.
    pub(crate) fn mouse(&mut self, event: MouseEvent) {
        if !matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) {
            return;
        }

        let at = Position::new(event.column, event.row);

        let Some(&(_, row)) = self.hits.iter().find(|(rect, _)| rect.contains(at)) else {
            return;
        };

        if self.editing {
            self.finish();
        }

        self.cursor = row;
        self.activate();
    }

    fn row(&self) -> Row {
        self.rows().get(self.cursor).copied().unwrap_or(Row::Kind)
    }

    /// ←→: kind or status changed, 0 change on the text rows.
    fn change(&mut self, forward: bool) {
        match self.row() {
            Row::Kind => self.cycle_kind(forward),
            Row::Status => self.toggle_status(),
            _ => {}
        }
    }

    /// enter: kind to the next, status toggled, a text row (or the key) opened for edit.
    fn activate(&mut self) {
        let row = self.row();

        match row {
            Row::Kind => self.cycle_kind(true),
            Row::Status => self.toggle_status(),
            _ => {
                self.editing = true;
                self.entry = text_index(row).map_or_default(|i| self.texts[i].text());
            }
        }
    }

    fn edit_key(&mut self, key: KeyEvent) {
        let index = text_index(self.row());

        match key.code {
            KeyCode::Enter | KeyCode::Tab => self.finish(),
            KeyCode::Esc => self.undo_edit(index),
            _ => match index {
                Some(i) => {
                    self.texts[i].key(key);
                }
                None => secret_key(&mut self.secret, key),
            },
        }
    }

    /// esc: the text as it was at entry, the typed key dropped, 0 write.
    fn undo_edit(&mut self, index: Option<usize>) {
        if let Some(i) = index {
            self.texts[i].set_text(&self.entry);
        }

        self.secret.clear();
        self.editing = false;
    }

    /// The edit done: a text row → the file, the key → the keychain.
    fn finish(&mut self) {
        self.editing = false;

        match self.row() {
            Row::Key => self.store_key(),
            _ => self.save(),
        }
    }
}

/// A key into the masked key field: chars in, backspace out.
fn secret_key(secret: &mut String, key: KeyEvent) {
    match key.code {
        KeyCode::Char(char) if !key.modifiers.contains(KeyModifiers::CONTROL) => secret.push(char),
        KeyCode::Backspace | KeyCode::Char('u' | 'w') => {
            crate::ui::textarea::delete_key(secret, &key);
        }
        _ => {}
    }
}
