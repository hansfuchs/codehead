//! A form on the screen: 1 row per setting (its label, its value), a blank row between them;
//! below the rows the focused setting in full: what it does, its default, its key, its env var.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::UnicodeWidthStr;

use super::form::{Form, Hit};
use super::kinds::{self, Kind};
use super::page::Page;
use crate::ui::theme;

const LABEL: usize = 22;
/// A form is never wider: a row reads as 1 line.
pub(super) const WIDE: u16 = 96;

enum Item {
    /// The title of a section, above its rows (all sections in 1 list).
    Heading(usize),
    /// What the open section sets.
    About(usize),
    Row(usize),
    Gap,
}

/// TEXT in rows of max. WIDTH columns, broken between words.
pub(super) fn wrapped(text: &str, width: usize) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();

    for word in text.split_whitespace() {
        match rows.last_mut() {
            Some(row) if row.width() + 1 + word.width() <= width => {
                row.push(' ');
                row.push_str(word);
            }
            _ => rows.push(word.to_string()),
        }
    }

    rows
}

impl Form {
    pub(crate) fn draw(&mut self, frame: &mut Frame, area: Rect, active: bool) {
        self.hits.clear();

        if area.height < 4 || area.width < 30 {
            return;
        }

        let area = Rect {
            width: area.width.min(WIDE),
            ..area
        };

        if self.specs.is_empty() {
            frame.render_widget(Paragraph::new(Line::styled("0 settings here", theme::muted())), area);
            return;
        }

        let detail = self.detail(usize::from(area.width));
        let room = area.height - 1;
        let below = (detail.len() as u16).min(room / 2);
        let rows = Rect {
            height: room - below,
            ..area
        };

        if self.page.is_some() {
            self.draw_page(frame, rows, active);
        } else {
            self.draw_rows(frame, rows, active);
        }

        frame.render_widget(
            Paragraph::new(detail),
            Rect {
                y: rows.bottom(),
                height: below,
                ..area
            },
        );
        self.draw_foot(frame, area);

        if active && let Some((paths, input)) = self.path_input() {
            let avoid = input.area();

            paths.render(frame, input, area, avoid);
        }
    }

    fn items(&self) -> Vec<Item> {
        let headed = !self.paged || self.changed_only;
        let mut items = Vec::new();
        let mut last = None;

        if !headed {
            items.extend([Item::About(self.section), Item::Gap]);
        }

        for i in self.visible() {
            let section = self.section_of(i);

            let opens = headed && last != Some(section);

            items.extend(
                opens
                    .then_some([Item::Heading(section), Item::Gap])
                    .into_iter()
                    .flatten(),
            );
            last = Some(section);
            items.extend([Item::Row(i), Item::Gap]);
        }

        items
    }

    fn draw_rows(&mut self, frame: &mut Frame, area: Rect, active: bool) {
        let items = self.items();
        let view = usize::from(area.height);

        if !items.iter().any(|item| matches!(item, Item::Row(_))) {
            let text = "0 settings off their default · m: every setting";

            frame.render_widget(Paragraph::new(Line::styled(text, theme::muted())), area);
            return;
        }

        let at = items
            .iter()
            .position(|item| matches!(item, Item::Row(i) if *i == self.focus))
            .unwrap_or(0);

        // the heading of the focused row stays in view with it
        let head = items[..at]
            .iter()
            .rposition(|item| matches!(item, Item::Row(_)))
            .map_or(0, |row| row + 2);

        self.offset = self.offset.min(head).max((at + 1).saturating_sub(view));

        for (y, item) in items.iter().skip(self.offset).take(view).enumerate() {
            let row = Rect {
                y: area.y + y as u16,
                height: 1,
                ..area
            };

            self.draw_item(frame, row, item, active);
        }
    }

    fn draw_item(&mut self, frame: &mut Frame, row: Rect, item: &Item, active: bool) {
        let section = |at: usize| self.sections.get(at).copied();

        let line = match *item {
            Item::Gap => return,
            Item::Row(i) => return self.draw_row(frame, row, i, active),
            Item::About(at) => Line::styled(section(at).map_or("", |found| found.about), theme::muted()),
            Item::Heading(at) => Line::from(vec![
                Span::styled(section(at).map_or("", |found| found.title), theme::accent_bold()),
                Span::styled(
                    format!("  {}", section(at).map_or("", |found| found.about)),
                    theme::muted(),
                ),
            ]),
        };

        frame.render_widget(Paragraph::new(line), row);
    }

    fn draw_row(&mut self, frame: &mut Frame, row: Rect, i: usize, active: bool) {
        let focused = i == self.focus;
        let set = !self.values[i].is_empty();

        let row = theme::outdent(row);

        let mut spans = vec![
            Span::styled(
                format!(" {:<LABEL$}", self.specs[i].label),
                if focused { theme::bold() } else { theme::text() },
            ),
            Span::styled(if set { "● " } else { "  " }, theme::accent()),
        ];
        let editing = focused && self.edit.is_some();

        if !editing {
            spans.extend(self.value_spans(i, usize::from(row.width).saturating_sub(LABEL + 3)));
        }

        let style = if focused { theme::panel() } else { theme::text() };

        frame.render_widget(Paragraph::new(Line::from(spans)).style(style), row);
        self.hits.push((row, Hit::Row(i)));

        if focused && active && !editing {
            theme::cursor_row(frame.buffer_mut(), row);
        }

        let left = (LABEL as u16 + 3).min(row.width);

        if editing && let Some(input) = &mut self.edit {
            input.render(
                frame,
                Rect {
                    x: row.x + left,
                    width: row.width - left,
                    ..row
                },
                active,
            );
        }
    }

    /// The value of setting I as its row shows it in ROOM columns. 0 value of its own: what holds, muted.
    fn value_spans(&self, i: usize, room: usize) -> Vec<Span<'static>> {
        let value = &self.values[i];

        if value.is_empty() {
            let default = self.default_of(i);

            return vec![Span::styled(fit_default(&default, room), theme::muted())];
        }

        match self.specs[i].kind {
            Kind::Color => {
                let color = crate::domain::palette::parse_hex(value);

                vec![
                    Span::styled("██ ", color.map_or(theme::muted(), theme::fg)),
                    Span::styled(value.clone(), theme::text()),
                ]
            }
            Kind::List(entries) => counted(entries, &kinds::split(value, entries), room),
            Kind::Pairs { entries, alias } => {
                let names: Vec<String> = kinds::split_pairs(value, alias)
                    .into_iter()
                    .map(|pair| pair.0)
                    .collect();

                counted(entries, &names, room)
            }
            Kind::Path => vec![Span::styled(crate::ui::text_wrap::tail(value, room), theme::text())],
            _ => vec![Span::styled(crate::ui::thread_card::fit(value, room), theme::text())],
        }
    }

    /// The focused setting in full, below a rule: its help, its options, its default, its key.
    fn detail(&self, width: usize) -> Vec<Line<'static>> {
        let Some(spec) = self.specs.get(self.focus) else {
            return Vec::new();
        };

        let default = self.default_of(self.focus);
        let value = &self.values[self.focus];
        let held = if value.is_empty() { &default } else { value };

        let env = if spec.env.is_empty() {
            String::new()
        } else {
            format!(" · env: {}", spec.env)
        };

        let meta = format!("default: {default} · key: {}{env}", spec.key);
        let mut lines = vec![Line::styled("─".repeat(width), theme::line())];

        lines.extend(
            wrapped(spec.help, width)
                .into_iter()
                .map(|text| Line::styled(text, theme::text())),
        );

        if let (Kind::Choice(choices), None) = (spec.kind, &self.page) {
            lines.extend(choices.iter().map(|choice| choice_line(choice, choice.0 == held)));
        }

        lines.extend(
            wrapped(&meta, width)
                .into_iter()
                .map(|text| Line::styled(text, theme::muted())),
        );

        if !spec.env.is_empty() && std::env::var_os(spec.env).is_some() {
            lines.push(Line::styled(
                format!("{} is set: it wins over this setting", spec.env),
                theme::fg(theme::pal().caution()),
            ));
        }

        lines
    }

    fn draw_foot(&self, frame: &mut Frame, area: Rect) {
        let style = if self.error {
            theme::fg(theme::pal().error())
        } else {
            theme::muted()
        };

        crate::ui::text_wrap::draw_foot(frame, area, &self.status, style, 3);
    }

    /// Keys of the help bar.
    pub(crate) fn help(&self) -> &'static [(&'static str, &'static str)] {
        match &self.page {
            Some(page) if page.typing() => &[("enter", "apply"), ("↑↓", "field"), ("esc", "back")],
            Some(Page::Options(_)) => &[("↑↓", "move"), ("enter", "pick"), ("esc", "back")],
            Some(Page::Listing(_)) => &[("a", "add"), ("enter", "edit"), ("d d", "delete"), ("esc", "back")],
            None if self.edit.is_some() => &[("enter", "apply"), ("esc", "cancel")],
            None => &[
                ("enter", "edit"),
                ("space", "next option"),
                ("ctrl+d", "default"),
                ("m", "not default only"),
                ("ctrl+f", "search"),
                ("←", "sections"),
            ],
        }
    }
}

/// DEFAULT in ROOM columns. A path: its end shows, the part that tells 2 of them apart.
fn fit_default(default: &str, room: usize) -> String {
    if default.starts_with('/') {
        crate::ui::text_wrap::tail(default, room)
    } else {
        crate::ui::thread_card::fit(default, room)
    }
}

/// A list value on its row of ROOM columns: how many entries, then the entries.
fn counted(entries: kinds::Entries, texts: &[String], room: usize) -> Vec<Span<'static>> {
    let name = if texts.len() == 1 { entries.one } else { entries.many };

    let count = Span::styled(format!("{} {name}", texts.len()), theme::text());
    let listed = crate::ui::thread_card::fit(&format!(" · {}", texts.join(", ")), room.saturating_sub(count.width()));

    vec![count, Span::styled(listed, theme::muted())]
}

/// An option of a setting below its help: the held 1 marked.
fn choice_line(choice: &(&'static str, &'static str), held: bool) -> Line<'static> {
    let name = if held {
        theme::accent().add_modifier(Modifier::BOLD)
    } else {
        theme::text()
    };

    Line::from(vec![
        Span::styled(if held { "● " } else { "  " }, theme::accent()),
        Span::styled(format!("{:<10}", choice.0), name),
        Span::styled(format!(" {}", choice.1), theme::muted()),
    ])
}

#[cfg(test)]
#[path = "settings_form_draw_tests.rs"]
mod tests;
