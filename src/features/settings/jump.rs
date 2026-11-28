//! ctrl+f in a settings form: type a field's name (or a word of its help), the focus goes to the
//! best match as you type; enter keeps it, esc goes back to the field before.

use super::{Action, Form, KeyCode, KeyEvent, KeyModifiers};

/// The jump while it runs: the typed text, the field the focus had before.
#[derive(Default)]
pub(crate) struct Jump {
    pub(crate) query: String,
    before: usize,
}

impl Form {
    /// ctrl+f: the jump starts. Else, while it runs: its keys. None: 0 jump key.
    pub(crate) fn jump_key(&mut self, key: KeyEvent) -> Option<Action> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

        if self.jump.is_some() {
            self.jump_running(key, ctrl);
            return Some(Action::None);
        }

        if !(ctrl && key.code == KeyCode::Char('f')) {
            return None;
        }

        self.jump = Some(Jump {
            query: String::new(),
            before: self.focus,
        });
        Some(Action::None)
    }

    /// A key while the jump runs: the query, enter, esc.
    fn jump_running(&mut self, key: KeyEvent, ctrl: bool) {
        match key.code {
            KeyCode::Esc => {
                let before = self.jump.take().map_or(self.focus, |jump| jump.before);

                self.focus = before;
                self.focus_input();
            }
            KeyCode::Enter => self.jump = None,
            KeyCode::Backspace => self.edit_query(None),
            KeyCode::Char(letter) if !ctrl => self.edit_query(Some(letter)),
            _ => {}
        }
    }

    /// LETTER onto the query (None: its last letter off), the focus on the best match.
    fn edit_query(&mut self, letter: Option<char>) {
        let Some(jump) = self.jump.as_mut() else { return };

        match letter {
            Some(letter) => jump.query.push(letter),
            None => {
                jump.query.pop();
            }
        }

        self.jump_to_best();
    }

    /// The focus on the plain field that matches the query best (its label first, then its key
    /// and help).
    fn jump_to_best(&mut self) {
        let Some(query) = self.jump.as_ref().map(|jump| jump.query.clone()) else {
            return;
        };

        if query.is_empty() {
            return;
        }

        let score = |i: usize| {
            let spec = &self.specs[i];
            let label = crate::domain::matcher::fuzzy(&query, spec.label).map(|score| score * 4);
            let rest = crate::domain::matcher::fuzzy(&query, &format!("{} {}", spec.key, spec.help));

            label.max(rest)
        };

        if let Some(best) = (0..self.plain())
            .filter_map(|i| score(i).map(|value| (value, i)))
            .max_by_key(|&(value, i)| (value, std::cmp::Reverse(i)))
        {
            self.focus = best.1;
            self.focus_input();
        }
    }
}

#[cfg(test)]
#[path = "settings_jump_tests.rs"]
mod tests;
