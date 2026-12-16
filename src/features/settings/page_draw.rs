//! The page of a setting on the screen: its options, or its entries with the add row.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::UnicodeWidthStr;

use super::form::{Form, Hit};
use super::page::{Input, Listing, Options, Page};
use crate::ui::theme;

const NAME: u16 = 20;

/// The style of row ROW of a page: the cursor's row a pill.
fn row_style(cursor: bool, active: bool) -> Style {
    match (cursor, active) {
        (true, true) => theme::pill(),
        (true, false) => theme::pill_dim(),
        _ => theme::text(),
    }
}

/// The rows of a page in view: CURSOR stays in it.
fn window(cursor: usize, rows: usize, view: usize) -> std::ops::Range<usize> {
    let start = (cursor + 1).saturating_sub(view);

    start..rows.min(start + view)
}

impl Form {
    pub(super) fn draw_page(&mut self, frame: &mut Frame, area: Rect, active: bool) {
        let Some(mut page) = self.page.take() else { return };
        let label = self.specs[self.focus].label;

        let about = match &page {
            Page::Options(_) => "pick 1".to_string(),
            Page::Listing(_) => {
                let entries = self.kind().entries();
                let count = self.entries().len();

                format!(
                    "{count} {}",
                    entries.map_or("", |found| if count == 1 { found.one } else { found.many })
                )
            }
        };

        let title = Line::from(vec![
            Span::styled(label, theme::accent_bold()),
            Span::styled(format!(" · {about}"), theme::muted()),
        ]);

        frame.render_widget(Paragraph::new(title), Rect { height: 1, ..area });

        let body = Rect {
            y: area.y + 2.min(area.height),
            height: area.height.saturating_sub(2),
            ..area
        };

        match &mut page {
            Page::Options(options) => self.draw_options(frame, body, options, active),
            Page::Listing(listing) => self.draw_listing(frame, body, listing, active),
        }

        self.page = Some(page);
    }

    fn draw_options(&mut self, frame: &mut Frame, area: Rect, options: &mut Options, active: bool) {
        let rows = options.choices.len() + usize::from(options.free);
        let value = self.values[self.focus].clone();
        let names = options.choices.iter().map(|option| option.value.width());

        let look = Look {
            held: if value.is_empty() {
                self.default_of(self.focus)
            } else {
                value.clone()
            },
            wide: names.max().unwrap_or(0).clamp(8, 24),
            value,
            active,
        };

        for (y, row) in window(options.cursor, rows, usize::from(area.height)).enumerate() {
            let rect = theme::outdent(Rect {
                y: area.y + y as u16,
                height: 1,
                ..area
            });

            self.hits.push((rect, Hit::Pick(row)));
            draw_option(frame, rect, row, options, &look);
        }
    }

    fn draw_listing(&mut self, frame: &mut Frame, area: Rect, listing: &mut Listing, active: bool) {
        let found = self.kind().entries();

        let shown = Shown {
            entries: self.entries(),
            pairs: self.kind().pairs(),
            one: found.map_or("", |entry| entry.one),
            active,
        };
        let view = usize::from(area.height.saturating_sub(2)).max(1);
        let rows = window(listing.cursor, shown.entries.len() + 1, view);
        let after = area.y + rows.len() as u16 + 1;

        for (y, row) in rows.enumerate() {
            let rect = theme::outdent(Rect {
                y: area.y + y as u16,
                height: 1,
                ..area
            });

            self.hits.push((rect, Hit::Pick(row)));
            draw_entry(frame, rect, row, listing, &shown);
        }

        let always = found.map_or("", |entry| entry.always);

        if !always.is_empty() && after < area.bottom() {
            frame.render_widget(
                Paragraph::new(Line::styled(format!("always: {always}"), theme::muted())),
                Rect {
                    y: after,
                    height: 1,
                    ..area
                },
            );
        }
    }
}

/// What the rows of an options page share.
struct Look {
    /// The value that holds now (the setting's own, else its default).
    held: String,
    value: String,
    /// The columns of the option names.
    wide: usize,
    active: bool,
}

/// Option ROW of the page in RECT. Past the options: "other", a typed value.
fn draw_option(frame: &mut Frame, rect: Rect, row: usize, options: &mut Options, look: &Look) {
    let cursor = row == options.cursor;
    let wide = look.wide;

    if cursor && let Some(input) = &mut options.input {
        draw_input(frame, rect, 3, input, look.active);
        return;
    }

    let (name, about) = match options.choices.get(row) {
        Some(option) => (option.value.clone(), option.about.clone()),
        None => ("other".to_string(), format!("a value of your own: {}", look.value)),
    };

    let mark = if name == look.held { "●" } else { " " };
    let style = row_style(cursor, look.active);

    let line = Line::from(vec![
        Span::styled(format!(" {mark} {name:<wide$}"), style),
        Span::styled(format!("  {about}"), if cursor { style } else { theme::muted() }),
    ]);

    frame.render_widget(Paragraph::new(line).style(style), rect);
}

/// What the rows of an entries page share.
struct Shown {
    entries: Vec<(String, String)>,
    pairs: bool,
    /// What 1 entry is called.
    one: &'static str,
    active: bool,
}

/// Entry ROW of the page in RECT. Past the entries: the add row.
fn draw_entry(frame: &mut Frame, rect: Rect, row: usize, listing: &mut Listing, shown: &Shown) {
    let cursor = row == listing.cursor;

    if cursor && let Some(input) = &mut listing.input {
        draw_entry_input(frame, rect, input, shown.active);
        return;
    }

    let text = match shown.entries.get(row) {
        Some((name, target)) if shown.pairs => format!(" {name:<18} → {target}"),
        Some((name, _)) => format!(" {name}"),
        None => format!(" + add {}", shown.one),
    };

    let armed = if cursor && listing.armed {
        "   d again: delete"
    } else {
        ""
    };

    frame.render_widget(
        Paragraph::new(format!("{text}{armed}")).style(row_style(cursor, shown.active)),
        rect,
    );
}

/// INPUT in ROW from column LEFT on, on the panel bg.
fn draw_input(frame: &mut Frame, row: Rect, left: u16, input: &mut crate::ui::textarea::TextArea, focused: bool) {
    let left = left.min(row.width);

    frame.render_widget(Paragraph::new("").style(theme::panel()), row);
    input.render(
        frame,
        Rect {
            x: row.x + left,
            width: row.width - left,
            ..row
        },
        focused,
    );
}

/// The input of an entry in ROW: its text, or its name → its target.
fn draw_entry_input(frame: &mut Frame, row: Rect, input: &mut Input, active: bool) {
    let part = input.part;

    frame.render_widget(Paragraph::new("").style(theme::panel()), row);

    if input.fields.len() < 2 || row.width < NAME + 12 {
        if let Some(field) = input.fields.get_mut(part) {
            draw_input(frame, row, 1, field, active);
        }

        return;
    }

    let name = Rect {
        x: row.x + 1,
        width: NAME,
        ..row
    };
    let arrow = Rect {
        x: name.right(),
        width: 3,
        ..row
    };
    let target = Rect {
        x: arrow.right(),
        width: row.right() - arrow.right(),
        ..row
    };

    frame.render_widget(Paragraph::new(" → ").style(theme::muted()), arrow);
    input.fields[0].render(frame, name, active && part == 0);
    input.fields[1].render(frame, target, active && part == 1);
}

#[cfg(test)]
#[path = "settings_page_draw_tests.rs"]
mod tests;
