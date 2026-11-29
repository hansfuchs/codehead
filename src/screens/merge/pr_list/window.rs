//! The last filter line: a window of days over the PRs' last activity, `updated   from <day>
//! to <day>`. ←→ walk the 2 fields, enter (or a click on a field) opens the date picker under
//! it, backspace takes the field's day away ("any": 0 limit on that side).

use ratatui::Frame;
use ratatui::crossterm::event::{KeyEvent, MouseEvent};
use ratatui::layout::{Position, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::UnicodeWidthStr;

use super::filters::{self, Filters};
use crate::ui::date_picker::{DatePicker, Day, Picked};
use crate::ui::theme;

const FIELDS: [&str; 2] = ["from", "to"];

#[derive(Default)]
pub(super) struct Window {
    /// The field with the keys: 0 from, 1 to.
    pub field: usize,
    picker: Option<DatePicker>,
    /// Last draw: the area of each field.
    rects: [Rect; 2],
}

impl Window {
    /// The date picker is open: every key and click is its own.
    pub(super) fn picking(&self) -> bool {
        self.picker.is_some()
    }

    /// ←→: the other field.
    pub(super) fn step(&mut self, delta: isize) {
        self.field = (self.field as isize + delta).rem_euclid(2) as usize;
    }

    /// The date picker opens on the field with the keys, on its day (0 day: today).
    pub(super) fn open(&mut self, filters: &Filters) {
        self.picker = Some(DatePicker::new(days(filters)[self.field], Day::today()));
    }

    pub(super) fn close(&mut self) {
        self.picker = None;
    }

    /// A key for the open picker. True: the window changed.
    pub(super) fn key(&mut self, key: KeyEvent, filters: &mut Filters) -> bool {
        let Some(picker) = &mut self.picker else {
            return false;
        };

        let out = picker.key(key);

        self.apply(out, filters)
    }

    /// A mouse event for the open picker. True: the window changed.
    pub(super) fn mouse(&mut self, event: MouseEvent, filters: &mut Filters) -> bool {
        let Some(picker) = &mut self.picker else {
            return false;
        };

        let out = picker.mouse(event);

        self.apply(out, filters)
    }

    fn apply(&mut self, out: Picked, filters: &mut Filters) -> bool {
        let day = match out {
            Picked::Open => return false,
            Picked::Closed => None,
            Picked::Day(day) => Some(Some(day)),
            Picked::Any => Some(None),
        };

        self.picker = None;

        day.is_some_and(|day| self.set(day, filters))
    }

    /// Backspace: the field with the keys has 0 day. True: the window changed.
    pub(super) fn clear(&mut self, filters: &mut Filters) -> bool {
        self.set(None, filters)
    }

    fn set(&self, day: Option<Day>, filters: &mut Filters) -> bool {
        let before = days(filters);

        filters.set_day(self.field, day);
        before != days(filters)
    }

    /// A click at AT on a field: it has the keys. True: a field was hit.
    pub(super) fn click(&mut self, at: Position) -> bool {
        let Some(field) = self.rects.iter().position(|rect| rect.contains(at)) else {
            return false;
        };

        self.field = field;

        true
    }

    /// The line on ROW, as the lines of choices: the lead, then each field's name and its day.
    /// FOCUSED: the line has the keys.
    pub(super) fn draw(&mut self, frame: &mut Frame, row: Rect, filters: &Filters, focused: bool) {
        let lead = format!("{}    ", filters::Line::Updated.lead());
        let mut x = row.x + lead.width() as u16;
        let mut spans = vec![Span::styled(lead, theme::muted())];

        for (field, day) in days(filters).into_iter().enumerate() {
            let name = format!("{} ", FIELDS[field]);
            let text = format!(" {} ", day.map_or("any".into(), Day::label));
            let on = self.field == field && (focused || self.picker.is_some());

            let style = match day {
                _ if on => theme::tab(true, true),
                Some(_) => theme::tab(true, false),
                None => theme::muted(),
            };

            x += name.width() as u16;
            self.rects[field] = Rect {
                x,
                y: row.y,
                width: (text.width() as u16).min(row.right().saturating_sub(x)),
                height: 1,
            };
            x += text.width() as u16 + 2;
            spans.push(Span::styled(name, theme::muted()));
            spans.push(Span::styled(text, style));
            spans.push(Span::raw("  "));
        }

        frame.render_widget(Paragraph::new(Line::from(spans)), row);
    }

    /// The open picker under its field, inside BOUNDS (over the PR rows).
    pub(super) fn draw_picker(&mut self, frame: &mut Frame, bounds: Rect) {
        let anchor = self.rects[self.field];

        if let Some(picker) = &mut self.picker {
            picker.draw(frame, anchor, bounds, &format!("updated {}", FIELDS[self.field]));
        }
    }

    /// Tests: the area of FIELD (last draw).
    #[cfg(test)]
    pub(super) fn rect_of(&self, field: usize) -> Rect {
        self.rects[field]
    }
}

fn days(filters: &Filters) -> [Option<Day>; 2] {
    [filters.from, filters.to]
}
