//! The rail: every section of the settings, 1 level, in groups. ↑↓ opens a section at once.

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

use super::{Action, Settings, Sub};
use crate::ui::theme;

/// An entry of the rail: what it opens (SECTION: of the codehead form).
#[derive(Clone, Copy)]
pub(super) struct Entry {
    pub(super) sub: Sub,
    pub(super) section: usize,
    pub(super) label: &'static str,
    /// The title of its group.
    pub(super) group: &'static str,
}

const OTHERS: [(Sub, &str, &str); 6] = [
    (Sub::Harnesses, "harnesses", "agents"),
    (Sub::Mcp, "mcp servers", "agents"),
    (Sub::Shortcuts, "shortcuts", "agents"),
    (Sub::Flows, "flows", "agents"),
    (Sub::Trackers, "trackers", "repo"),
    (Sub::Projects, "projects", "repo"),
];

impl Settings {
    /// The entries, top to bottom.
    pub(super) fn entries(&self) -> Vec<Entry> {
        let sections = self.form.sections.iter().enumerate().map(|(section, found)| Entry {
            sub: Sub::Codehead,
            section,
            label: found.title,
            group: "codehead",
        });

        let others = OTHERS.iter().map(|&(sub, label, group)| Entry {
            sub,
            section: 0,
            label,
            group,
        });

        sections.chain(others).collect()
    }

    /// The open entry.
    pub(super) fn entry(&self) -> usize {
        self.entries()
            .iter()
            .position(|entry| {
                entry.sub == self.sub && (entry.sub != Sub::Codehead || entry.section == self.form.section)
            })
            .unwrap_or(0)
    }

    /// Entry AT opens.
    pub(super) fn go(&mut self, at: usize) {
        let Some(entry) = self.entries().get(at).copied() else {
            return;
        };

        self.switch(entry.sub);

        if entry.sub == Sub::Codehead {
            self.form.open_section(entry.section);
        }
    }

    pub(super) fn rail_key(&mut self, key: KeyEvent) -> Action {
        let at = self.entry();

        match key.code {
            KeyCode::Up | KeyCode::Char('k') if at == 0 => return Action::Header,
            KeyCode::Up | KeyCode::Char('k') => self.go(at - 1),
            KeyCode::Down | KeyCode::Char('j') => self.go(at + 1),
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Enter => {
                self.rail = false;
                self.focus_input();
            }
            _ => {}
        }

        Action::None
    }

    /// The rail in AREA, as the sidebar of a thread: the section bg, lowercase titles on the
    /// panel bg.
    pub(super) fn draw_rail(&mut self, frame: &mut Frame, area: Rect, active: bool) {
        self.rail_hits.clear();
        self.rail_area = area;
        theme::fill(frame.buffer_mut(), area, theme::section());

        let open = self.entry();
        let rows = self.rail_rows(open, active && self.rail);
        let view = usize::from(area.height);
        let top = rows.iter().position(|row| row.1 == Some(open)).unwrap_or(0);

        self.rail_offset = self.rail_offset.min(top).max((top + 1).saturating_sub(view));

        for (y, (line, entry)) in rows.into_iter().skip(self.rail_offset).take(view).enumerate() {
            let row = Rect {
                y: area.y + y as u16,
                height: 1,
                ..area
            };
            let style = entry.map_or(theme::panel(), |_| line.style);

            frame.render_widget(Paragraph::new(line).style(style), row);
            self.rail_hits.extend(entry.map(|at| (row, at)));
        }
    }

    /// The rows of the rail: the title of a group (None), then its entries. OPEN: the open
    /// entry, a pill (KEYS: the rail has the keys).
    fn rail_rows(&self, open: usize, keys: bool) -> Vec<(Line<'static>, Option<usize>)> {
        let entries = self.entries();

        entries
            .iter()
            .enumerate()
            .flat_map(|(at, entry)| {
                let first = at == 0 || entries[at - 1].group != entry.group;
                let title = first.then(|| (Line::styled(format!(" {}", entry.group), theme::muted()), None));

                let style = match (at == open, keys) {
                    (true, true) => theme::pill(),
                    (true, false) => theme::pill_dim(),
                    _ => theme::text(),
                };

                title
                    .into_iter()
                    .chain([(Line::styled(format!("  {}", entry.label), style), Some(at))])
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "settings_rail_tests.rs"]
mod tests;
