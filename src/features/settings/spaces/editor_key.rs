//! Keys and clicks of a space's rows.

use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Position;

use super::editor::{Editor, Row, Step, Stop};
use crate::ui::textarea::TextArea;

impl Editor {
    pub(super) fn key(&mut self, key: KeyEvent) -> Step {
        if self.input.is_some() {
            return self.input_key(key);
        }

        let armed = std::mem::take(&mut self.armed);
        let stop = self.stop();
        let last = self.stops().len() - 1;

        match key.code {
            KeyCode::Up | KeyCode::Char('k') | KeyCode::BackTab if self.focus == 0 => return Step::Up,
            KeyCode::Up | KeyCode::Char('k') | KeyCode::BackTab => self.focus -= 1,
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => self.focus = (self.focus + 1).min(last),
            KeyCode::Left | KeyCode::Char('h') if stop.row == Row::Color => return self.recolor(false),
            KeyCode::Right | KeyCode::Char('l') if stop.row == Row::Color => return self.recolor(true),
            KeyCode::Char('d') if armed => return self.delete(stop),
            KeyCode::Char('d') if self.item_of_list(stop) => {
                self.armed = true;
                self.done("d again · delete");
            }
            KeyCode::Char('r') if self.subscription(stop).is_some() => {
                return Step::Renew(self.subscription(stop).unwrap_or_default());
            }
            KeyCode::Enter => return self.activate(stop),
            KeyCode::Esc => return Step::Back,
            _ => {}
        }

        Step::Stay
    }

    /// A click: the stop under it focused and entered (a click into the open input: its cursor).
    pub(super) fn mouse(&mut self, event: MouseEvent) -> Step {
        if !matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) {
            return Step::Stay;
        }

        let at = Position::new(event.column, event.row);
        let Some(&(_, stop)) = self.hits.iter().find(|(rect, _)| rect.contains(at)) else {
            return Step::Stay;
        };

        if let Some(input) = self.input.as_mut().filter(|_| stop == self.focus) {
            input.mouse(event);
            return Step::Stay;
        }

        self.input = None;
        self.focus = stop;

        self.activate(self.stop())
    }

    /// STOP is a folder or a subscription: `d d` deletes it.
    pub(super) fn item_of_list(&self, stop: Stop) -> bool {
        match stop.row {
            Row::Folders => stop.item < self.space.roots.len(),
            Row::Subscriptions => stop.item < self.space.subscriptions.len(),
            _ => false,
        }
    }

    /// The subscription key at STOP.
    pub(super) fn subscription(&self, stop: Stop) -> Option<String> {
        (stop.row == Row::Subscriptions)
            .then(|| self.space.subscriptions.get(stop.item).cloned())
            .flatten()
    }

    fn recolor(&mut self, forward: bool) -> Step {
        self.cycle_color(forward);
        Step::Changed
    }

    /// `d d`: the folder or subscription at STOP out of the space (an account stays signed in).
    fn delete(&mut self, stop: Stop) -> Step {
        if !self.item_of_list(stop) {
            return Step::Stay;
        }

        let gone = match stop.row {
            Row::Folders => self.space.roots.remove(stop.item),
            _ => self.space.subscriptions.remove(stop.item),
        };

        self.refresh();
        self.done(format!("{gone} out of {}", self.space.name));
        Step::Changed
    }

    /// enter on STOP: an input opens, the color turns, a button acts.
    fn activate(&mut self, stop: Stop) -> Step {
        let adds = self.space.subscriptions.len();

        match stop.row {
            Row::Color => self.recolor(true),
            Row::Subscriptions if stop.item == adds => Step::SignIn("claude"),
            Row::Subscriptions if stop.item > adds => Step::SignIn("codex"),
            Row::Folders if stop.item < self.space.roots.len() => Step::Stay,
            Row::Subscriptions | Row::Agents | Row::Sandbox => Step::Stay,
            Row::Save => Step::Save,
            Row::Cancel => Step::Cancel,
            row => {
                let placeholder = match row {
                    Row::Folders => "a folder: ~/projects/work",
                    Row::Owners => "owners, comma between: acme, github.acme.com/team",
                    Row::Mcp => "mcp servers, comma between",
                    Row::Home => "a repo: ~/projects/notes",
                    _ => "",
                };

                let mut input = TextArea::new(true, placeholder);

                input.set_text(&self.text_of(row));
                self.input = Some(input);
                Step::Stay
            }
        }
    }

    /// A key into the open input: enter applies it, esc drops it.
    fn input_key(&mut self, key: KeyEvent) -> Step {
        let Some(input) = self.input.as_mut() else {
            return Step::Stay;
        };

        match key.code {
            KeyCode::Esc => {
                self.input = None;
                Step::Stay
            }
            KeyCode::Enter => {
                let text = input.text();

                self.input = None;
                self.typed(&text)
            }
            _ => {
                input.key(key);
                Step::Stay
            }
        }
    }

    /// TEXT into the focused row. Changed: the space differs.
    fn typed(&mut self, text: &str) -> Step {
        let stop = self.stop();
        let before = self.space.clone();

        if self.apply(stop, text) && self.space != before {
            self.refresh();
            return Step::Changed;
        }

        Step::Stay
    }

    pub(super) fn paste(&mut self, text: &str) {
        if let Some(input) = self.input.as_mut() {
            input.insert(&text.replace(['\n', '\r'], ""));
        }
    }
}
