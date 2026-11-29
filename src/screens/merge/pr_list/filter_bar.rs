//! The filter lines over the PR list: 1 row of choices per line, ↑↓ walk the lines, ←→ the
//! choices of the line with the keys, a click picks a choice and gives its line the keys. The
//! last line has 0 choices: the 2 date fields of the window (`window.rs`).

use ratatui::Frame;
use ratatui::layout::{Position, Rect};

use super::Entry;
use super::filters::{Choice, Filters, Line, Meta};
use super::window::Window;
use crate::ui::tab_group::TabGroup;

#[derive(Default)]
pub(super) struct FilterBar {
    pub picked: Filters,
    /// The line with the keys, an index into the lines that show (None: the PR rows have them).
    pub line: Option<usize>,
    /// 1 row of tabs per line (`Line` as index).
    groups: [TabGroup; 6],
    /// The line `updated`: its 2 date fields, their picker.
    pub window: Window,
}

impl FilterBar {
    /// Rows the bar takes.
    pub(super) fn height(meta: &Meta) -> u16 {
        Line::shown(meta).len() as u16
    }

    /// ↑: the line above (the 1st line: stays).
    pub(super) fn up(&mut self) {
        self.line = self.line.map(|line| line.saturating_sub(1));
    }

    /// ↓: the line below (the last line: the PR rows).
    pub(super) fn down(&mut self, meta: &Meta) {
        self.line = self
            .line
            .map(|line| line + 1)
            .filter(|line| *line < Line::shown(meta).len());
    }

    /// The last line gets the keys (↑ on the 1st PR row).
    pub(super) fn enter_from_below(&mut self, meta: &Meta) {
        self.line = Line::shown(meta).len().checked_sub(1);
    }

    /// ←→: DELTA choices on the line with the keys (the PR rows have them: the state line).
    /// True: the pick changed.
    pub(super) fn step(&mut self, delta: isize, entries: &[Entry], meta: &Meta) -> bool {
        let lines = Line::shown(meta);
        let line = self.line.and_then(|at| lines.get(at).copied()).unwrap_or(Line::State);

        if line == Line::Updated {
            self.window.step(delta);
            return false;
        }

        let choices = self.picked.choices(line, entries, meta);
        let group = &mut self.groups[line as usize];

        group.i = index_of(&choices, &self.picked.current(line));

        if !group.step(delta, choices.len()) {
            return false;
        }

        self.picked.set(choices[group.i].1.clone());

        true
    }

    /// The line `updated` has the keys.
    pub(super) fn on_window(&self, meta: &Meta) -> bool {
        self.line.and_then(|at| Line::shown(meta).get(at).copied()) == Some(Line::Updated)
    }

    /// A click at AT on LINE: its choice (the window: its field) is picked.
    fn hit(&mut self, line: Line, at: Position) -> bool {
        if line == Line::Updated {
            self.window.click(at)
        } else {
            self.groups[line as usize].click(at)
        }
    }

    /// A click at AT on a choice: picked, its line has the keys (a date field: its picker
    /// opens). True: a choice was hit.
    pub(super) fn click(&mut self, at: Position, entries: &[Entry], meta: &Meta) -> bool {
        click_choice(self, at, entries, meta)
    }

    /// The lines of READ (the PRs, who reads them) from the top of AREA. BRIEF: the sidebar, a
    /// choice as its 1st word (every scope fits its row). FOCUSED: the list has the keys.
    pub(super) fn draw(&mut self, frame: &mut Frame, area: Rect, read: (&[Entry], &Meta), brief: bool, focused: bool) {
        let shown = Line::shown(read.1);

        // the list lost the keys (tab, a click beside it): 0 picker without them
        if !focused {
            self.window.close();
        }

        for (at_line, line) in shown.into_iter().enumerate().take(usize::from(area.height)) {
            let row = Rect {
                y: area.y + at_line as u16,
                height: 1,
                ..area
            };
            let on = focused && self.line == Some(at_line);

            self.draw_line(frame, row, line, read, (brief, on));
        }
    }

    /// LINE on ROW: its choices (the window: its date fields). FLAGS: brief labels, the line has
    /// the keys.
    fn draw_line(&mut self, frame: &mut Frame, row: Rect, line: Line, read: (&[Entry], &Meta), flags: (bool, bool)) {
        let (entries, meta) = read;
        let (brief, on) = flags;

        if line == Line::Updated {
            self.window.draw(frame, row, &self.picked, on);
            return;
        }

        let choices = self.picked.choices(line, entries, meta);
        let labels: Vec<String> = choices
            .iter()
            .map(|(label, _)| short_label(line, label, brief))
            .collect();
        let group = &mut self.groups[line as usize];

        group.i = index_of(&choices, &self.picked.current(line));
        group.draw(frame, row, line.lead(), &labels, on);
    }

    /// Tests: the area of choice I on LINE (last draw).
    #[cfg(test)]
    pub(super) fn rect_of(&self, line: Line, i: usize) -> Option<Rect> {
        self.groups[line as usize].rect_of(i)
    }
}

/// The sidebar: a scope as its 1st word (`assigned to me` → `assigned`).
fn short_label(line: Line, label: &str, brief: bool) -> String {
    if brief && line == Line::Scope {
        label.split(' ').next().unwrap_or(label).to_string()
    } else {
        label.to_string()
    }
}

fn index_of(choices: &[(String, Choice)], current: &Choice) -> usize {
    choices.iter().position(|(_, choice)| choice == current).unwrap_or(0)
}

fn click_choice(bar: &mut FilterBar, at: Position, entries: &[Entry], meta: &Meta) -> bool {
    let lines = Line::shown(meta);

    let Some(at_line) = lines.iter().position(|line| bar.hit(*line, at)) else {
        return false;
    };

    let line = lines[at_line];

    bar.line = Some(at_line);

    if line == Line::Updated {
        bar.window.open(&bar.picked);
        return true;
    }

    let choices = bar.picked.choices(line, entries, meta);

    if let Some((_, choice)) = choices.get(bar.groups[line as usize].i) {
        bar.picked.set(choice.clone());
    }

    true
}
