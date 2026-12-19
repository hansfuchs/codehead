//! ctrl+f: the search over every setting of every section. Its label, its key, its help and
//! its options count. Enter opens the found setting.

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::form::Form;
use super::form_draw::wrapped;
use super::page::moved;
use super::{Settings, Spec, Sub};
use crate::domain::matcher;
use crate::ui::theme;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Target {
    /// Setting I of the codehead form.
    Codehead(usize),
    /// Setting I of the harnesses.
    Harness(usize),
    /// An entry of the rail.
    Entry(usize),
}

pub(super) struct Found {
    pub(super) target: Target,
    pub(super) label: String,
    /// Where it is: its section.
    pub(super) place: String,
    pub(super) key: &'static str,
    pub(super) help: &'static str,
}

#[derive(Default)]
pub(crate) struct Search {
    pub(crate) query: String,
    /// The query the results are of. None: 0 results yet.
    of: Option<String>,
    pub(super) results: Vec<Found>,
    pub(super) cursor: usize,
    offset: usize,
    hits: Vec<(Rect, usize)>,
}

impl Search {
    pub(super) fn row_at(&self, at: Position) -> Option<Rect> {
        self.hits
            .iter()
            .find(|(rect, _)| rect.contains(at))
            .map(|found| found.0)
    }
}

/// How well QUERY (lowercase) finds SPEC: its label first, its key, then its help and options.
fn rank(query: &str, spec: &Spec) -> Option<i64> {
    const TIER: i64 = 1_000_000;

    if query.is_empty() {
        return Some(0);
    }

    // the query as typed in the label or the key: before every looser match
    if spec.label.to_lowercase().contains(query) {
        return Some(4 * TIER);
    }

    if spec.key.contains(query) {
        return Some(3 * TIER);
    }

    if let Some(points) = matcher::fuzzy(query, spec.label) {
        return Some(2 * TIER + points);
    }

    if let Some(points) = matcher::fuzzy(query, spec.key) {
        return Some(TIER + points);
    }

    // the fixed options only: the others (agents, harnesses) read the disk, never per typed letter
    let named = matches!(spec.kind, super::kinds::Kind::Choice(choices)
        if choices.iter().any(|(option, about)| option.contains(query) || about.to_lowercase().contains(query)));

    (named || spec.help.to_lowercase().contains(query)).then_some(0)
}

/// The settings of FORM that QUERY finds, each with its rank.
fn of_form(form: &Form, query: &str, harness: bool) -> Vec<(i64, Found)> {
    form.specs
        .iter()
        .enumerate()
        .filter_map(|(i, spec)| {
            let title = form
                .sections
                .get(form.section_of(i))
                .map_or("", |section| section.title);

            let found = Found {
                target: if harness {
                    Target::Harness(i)
                } else {
                    Target::Codehead(i)
                },
                label: spec.label.to_string(),
                place: if harness {
                    format!("harnesses · {title}")
                } else {
                    title.to_string()
                },
                key: spec.key,
                help: spec.help,
            };

            Some((rank(query, spec)?, found))
        })
        .collect()
}

impl Settings {
    /// What a search looks through: every setting, every other section.
    pub(super) fn searched(&self) -> usize {
        let sections = self.entries().iter().filter(|entry| entry.sub != Sub::Codehead).count();

        self.form.specs.len() + self.harness.specs.len() + sections
    }

    /// The results of the query, the best first (the same rank: in the order of the rail).
    fn find(&self, query: &str) -> Vec<Found> {
        let query = query.trim().to_lowercase();
        let mut ranked = of_form(&self.form, &query, false);

        ranked.extend(of_form(&self.harness, &query, true));

        ranked.extend(
            self.entries()
                .into_iter()
                .enumerate()
                .filter(|(_, entry)| entry.sub != Sub::Codehead)
                .filter_map(|(at, entry)| {
                    let points = matcher::fuzzy(&query, &entry.label).filter(|_| !query.is_empty())?;

                    let found = Found {
                        target: Target::Entry(at),
                        label: entry.label,
                        place: "section".into(),
                        key: "",
                        help: "",
                    };

                    Some((5_000_000 + points, found))
                }),
        );

        ranked.sort_by_key(|found| std::cmp::Reverse(found.0));

        ranked.into_iter().map(|found| found.1).collect()
    }

    /// The results follow the query.
    fn refresh_search(&mut self) {
        let Some(query) = self.search.as_ref().map(|search| search.query.clone()) else {
            return;
        };
        if self
            .search
            .as_ref()
            .is_some_and(|search| search.of.as_ref() == Some(&query))
        {
            return;
        }

        let results = self.find(&query);

        if let Some(search) = &mut self.search {
            search.results = results;
            search.of = Some(query);
            search.cursor = 0;
            search.offset = 0;
        }
    }

    pub(super) fn search_key(&mut self, key: KeyEvent) {
        self.refresh_search();

        match key.code {
            KeyCode::Esc => {
                // the query goes first, then the search
                self.search = self
                    .search
                    .take()
                    .filter(|search| !search.query.is_empty())
                    .map(|_| Search::default());
                self.refresh_search();
                return;
            }
            KeyCode::Enter => {
                self.jump();
                return;
            }
            _ => {}
        }

        let Some(search) = &mut self.search else { return };
        let plain = !key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);

        match key.code {
            KeyCode::Backspace | KeyCode::Char('u' | 'w')
                if crate::ui::textarea::delete_key(&mut search.query, &key) => {}
            KeyCode::Char(letter) if plain => search.query.push(letter),
            KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown => {
                search.cursor = moved(&key, search.cursor, search.results.len());
            }
            _ => {}
        }

        self.refresh_search();
    }

    /// The result under the cursor opens, the keys in it.
    fn jump(&mut self) {
        let Some(search) = self.search.take() else { return };
        let Some(found) = search.results.get(search.cursor) else {
            return;
        };

        match found.target {
            Target::Codehead(i) => {
                self.switch(Sub::Codehead);
                self.form.show(i);
            }
            Target::Harness(i) => {
                self.switch(Sub::Harnesses);
                self.harness.show(i);
            }
            Target::Entry(at) => self.go(at),
        }

        self.rail = false;
        self.focus_input();
    }

    pub(super) fn search_mouse(&mut self, event: MouseEvent) {
        let at = Position::new(event.column, event.row);
        let Some(search) = &mut self.search else { return };
        let last = search.results.len().saturating_sub(1);
        let hit = search
            .hits
            .iter()
            .find(|(rect, _)| rect.contains(at))
            .map(|found| found.1);

        match (event.kind, hit) {
            (MouseEventKind::ScrollUp, _) => search.cursor = search.cursor.saturating_sub(1),
            (MouseEventKind::ScrollDown, _) => search.cursor = (search.cursor + 1).min(last),
            (MouseEventKind::Down(MouseButton::Left), Some(row)) => {
                search.cursor = row;
                self.jump();
            }
            _ => {}
        }
    }

    /// The results in AREA, 1 row each; below them the help of the result under the cursor.
    pub(super) fn draw_search(&mut self, frame: &mut Frame, area: Rect) {
        self.refresh_search();

        let Some(search) = &mut self.search else { return };

        search.hits.clear();

        if search.results.is_empty() {
            frame.render_widget(Paragraph::new(Line::styled("0 settings found", theme::muted())), area);
            return;
        }

        let help = search.results.get(search.cursor).map_or("", |found| found.help);
        let below = wrapped(help, usize::from(area.width.min(96))).len() as u16 + 1;
        let view = usize::from(area.height.saturating_sub(below.min(area.height / 2)));

        search.offset = search
            .offset
            .min(search.cursor)
            .max((search.cursor + 1).saturating_sub(view));

        for (y, row) in (search.offset..search.results.len()).take(view).enumerate() {
            let rect = theme::outdent(Rect {
                y: area.y + y as u16,
                height: 1,
                ..area
            });

            frame.render_widget(
                Paragraph::new(result_line(&search.results[row], row == search.cursor)),
                rect,
            );
            search.hits.push((rect, row));
        }

        crate::ui::filter_row::mark(
            frame.buffer_mut(),
            Rect {
                height: view as u16,
                ..area
            },
            &search.query,
        );

        let under = Rect {
            y: area.y + view as u16,
            height: area.height - view as u16,
            width: area.width.min(96),
            ..area
        };
        let mut lines = vec![Line::styled("─".repeat(usize::from(under.width)), theme::line())];

        lines.extend(
            wrapped(help, usize::from(under.width))
                .into_iter()
                .map(|text| Line::styled(text, theme::text())),
        );
        frame.render_widget(Paragraph::new(lines), under);
    }
}

fn result_line(found: &Found, cursor: bool) -> Line<'static> {
    let (name, rest) = if cursor {
        (theme::pill(), theme::pill())
    } else {
        (theme::text(), theme::muted())
    };

    let mut spans = vec![
        Span::styled(format!(" {:<26}", found.label), name),
        Span::styled(format!(" {:<16}", found.place), rest),
    ];

    if !found.key.is_empty() {
        spans.push(Span::styled(format!(" {} ", found.key), rest));
    }

    Line::from(spans)
}

#[cfg(test)]
#[path = "settings_search_tests.rs"]
mod tests;
