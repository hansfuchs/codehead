//! Keys and clicks of a space's rows.

use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Position;

use super::editor::{Editor, Row, Step, Stop};
use super::editor_draw::VALUE;
use crate::domain::spaces::COLORS;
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

    /// A click: the stop under it focused and entered (a click into the open input: its cursor; a
    /// click on another stop applies what the open input holds).
    pub(super) fn mouse(&mut self, event: MouseEvent) -> Step {
        if !matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) {
            return Step::Stay;
        }

        let at = Position::new(event.column, event.row);
        let Some(&(rect, stop)) = self.hits.iter().find(|(rect, _)| rect.contains(at)) else {
            return Step::Stay;
        };

        if let Some(input) = self.input.as_mut().filter(|_| stop == self.focus) {
            input.mouse(event);
            return Step::Stay;
        }

        let (applied, stop) = self.leave_input(stop);

        self.focus = stop;

        let clicked = match self.stop().row {
            Row::Color => self.pick_color(at.x.checked_sub(rect.x + VALUE)),
            _ => self.activate(self.stop()),
        };

        if clicked == Step::Stay { applied } else { clicked }
    }

    /// The open input applied before a click on STOP. (what it did, STOP after it: a new folder
    /// moves the stops below it.)
    fn leave_input(&mut self, stop: usize) -> (Step, usize) {
        let Some(input) = self.input.take() else {
            return (Step::Stay, stop);
        };

        let (from, count) = (self.focus, self.stops().len());
        let applied = self.typed(&input.text());
        let added = self.stops().len().saturating_sub(count);

        (applied, if stop > from { stop + added } else { stop })
    }

    /// A click on the color row, COLUMN columns into its value: the color there.
    fn pick_color(&mut self, column: Option<u16>) -> Step {
        let Some(color) = column.and_then(color_at) else {
            return Step::Stay;
        };

        self.space.color = color.to_string();
        Step::Changed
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

    /// The index in `free` of the subscription of 0 space at STOP.
    pub(super) fn free_at(&self, stop: Stop) -> Option<usize> {
        let held = self.space.subscriptions.len();

        (stop.row == Row::Subscriptions && stop.item >= held && stop.item < held + self.free.len())
            .then(|| stop.item - held)
    }

    /// Enter on a subscription of 0 space: it joins this space, the focus stays on its row.
    fn take_free(&mut self, at: usize) -> Step {
        let key = self.free.remove(at);

        self.space.subscriptions.push(key.clone());
        self.refresh();
        self.focus = self
            .stops()
            .iter()
            .position(|stop| self.subscription(*stop).as_deref() == Some(key.as_str()))
            .unwrap_or(self.focus);
        self.done(format!("{key} into {}", self.space.name));

        Step::Changed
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
            _ => self.drop_subscription(stop.item),
        };

        self.refresh();
        self.done(format!("{gone} out of {}", self.space.name));
        Step::Changed
    }

    /// Subscription AT out of the space, back among the ones of 0 space.
    fn drop_subscription(&mut self, at: usize) -> String {
        let gone = self.space.subscriptions.remove(at);

        self.free.push(gone.clone());
        self.free.sort();
        gone
    }

    /// enter on STOP: an input opens, the color turns, a subscription of 0 space joins, a button
    /// acts.
    fn activate(&mut self, stop: Stop) -> Step {
        let adds = self.space.subscriptions.len() + self.free.len();

        if let Some(at) = self.free_at(stop) {
            return self.take_free(at);
        }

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

/// The color COLUMN columns into the choices ` ▪ sky  ▪ mauve `, drawn without the 1st blank.
fn color_at(column: u16) -> Option<&'static str> {
    let mut end = 0;

    COLORS.into_iter().find(|name| {
        end += name.len() as u16 + 4;
        column + 1 < end
    })
}
