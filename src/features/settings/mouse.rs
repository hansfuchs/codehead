use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Position;

use super::form::{Form, Hit};
use super::page::Page;
use super::{Action, Settings, Sub};

impl Form {
    pub(crate) fn mouse(&mut self, event: MouseEvent) {
        if self
            .path_input()
            .is_some_and(|(paths, input)| paths.mouse(event, input))
        {
            return;
        }

        let at = Position::new(event.column, event.row);

        match event.kind {
            MouseEventKind::ScrollUp => self.wheel(-1),
            MouseEventKind::ScrollDown => self.wheel(1),
            MouseEventKind::Down(MouseButton::Left) => {
                let hit = self
                    .hits
                    .iter()
                    .find(|(rect, _)| rect.contains(at))
                    .map(|found| found.1);

                self.click(hit, event);
            }
            _ => self.input_mouse(event),
        }
    }

    fn input_mouse(&mut self, event: MouseEvent) {
        if let Some(input) = self.edit.as_mut().or_else(|| self.page.as_mut().and_then(Page::input)) {
            input.mouse(event);
        }
    }

    fn wheel(&mut self, by: isize) {
        let rows = self.entries().len() + 1;

        match &mut self.page {
            Some(Page::Options(options)) if options.input.is_none() => {
                let last = (options.choices.len() + usize::from(options.free)).saturating_sub(1);

                options.cursor = options.cursor.saturating_add_signed(by).min(last);
            }
            Some(Page::Listing(listing)) if listing.input.is_none() => {
                listing.cursor = listing.cursor.saturating_add_signed(by).min(rows - 1);
            }
            None if self.edit.is_none() => {
                let visible = self.visible();
                let at = visible.iter().position(|&i| i == self.focus).unwrap_or(0);
                let to = at.saturating_add_signed(by).min(visible.len().saturating_sub(1));

                self.focus = visible.get(to).copied().unwrap_or(self.focus);
            }
            _ => {}
        }
    }

    fn click(&mut self, hit: Option<Hit>, event: MouseEvent) {
        match hit {
            // the open input's own row: the click sets its cursor
            Some(Hit::Row(i)) if i == self.focus && self.edit.is_some() => self.input_mouse(event),
            Some(Hit::Row(i)) if i == self.focus => self.activate(),
            Some(Hit::Row(i)) => {
                self.commit();
                self.focus = i;
            }
            Some(Hit::Pick(row)) => self.click_page(row, event),
            None => {}
        }
    }

    /// A click on row ROW of the page: an option gets picked, an entry gets the cursor (a click
    /// on the cursor's entry: its input).
    fn click_page(&mut self, row: usize, event: MouseEvent) {
        let enter = ratatui::crossterm::event::KeyEvent::from(ratatui::crossterm::event::KeyCode::Enter);

        if self.typing() {
            self.input_mouse(event);
            return;
        }

        let count = self.entries().len();

        match &mut self.page {
            Some(Page::Options(options)) => {
                options.cursor = row;
                self.page_key(enter);
            }
            // the add row, the cursor's entry: its input
            Some(Page::Listing(listing)) if listing.cursor == row || row >= count => {
                listing.cursor = row;
                self.page_key(enter);
            }
            Some(Page::Listing(listing)) => listing.cursor = row,
            None => {}
        }
    }
}

impl Settings {
    pub(crate) fn mouse(&mut self, event: MouseEvent) -> Action {
        let at = Position::new(event.column, event.row);
        let click = matches!(event.kind, MouseEventKind::Down(MouseButton::Left));

        if self.search.is_some() {
            self.search_mouse(event);
            return Action::None;
        }

        if click && let Some(&(_, entry)) = self.rail_hits.iter().find(|(rect, _)| rect.contains(at)) {
            self.go(entry);
            self.rail = false;
            return Action::None;
        }

        if self.rail_area.contains(at) {
            return Action::None;
        }

        if click {
            self.rail = false;
        }

        match self.sub {
            Sub::Spaces => self.spaces.mouse(event),
            Sub::Codehead => self.form.mouse(event),
            Sub::Harnesses => self.harness.mouse(event),
            Sub::Mcp => self.mcp.mouse(event),
            Sub::Shortcuts => self.shortcuts.mouse(event),
            Sub::Trackers => self.trackers.mouse(event),
            Sub::Sequences | Sub::Agents => {}
        }

        Action::None
    }
}

#[cfg(test)]
#[path = "settings_mouse_tests.rs"]
mod tests;
