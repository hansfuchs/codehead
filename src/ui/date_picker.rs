//! A date picker: 1 month as a calendar in a popup at its field. ←→ a day, ↑↓ a week, page
//! up / down a month, < > a year, enter picks, t picks today, backspace picks 0 date ("any"),
//! esc closes. The mouse: a click on a day picks it, on ‹ › steps the month, on today / any
//! picks that, beside the popup closes it; the wheel steps the month.

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use serde::{Deserialize, Serialize};
use unicode_width::UnicodeWidthStr;

use crate::ui::dropdown;
use crate::ui::theme;

/// A calendar day of the local time zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct Day {
    pub year: i32,
    pub month: u8,
    /// The day of the month, from 1.
    pub date: u8,
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

impl Day {
    /// The local day of unix second `ts`.
    pub(crate) fn of(ts: u64) -> Day {
        let tm = local_time(ts);

        Day {
            year: tm.tm_year + 1900,
            month: (tm.tm_mon + 1) as u8,
            date: tm.tm_mday as u8,
        }
    }

    pub(crate) fn today() -> Day {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());

        Day::of(now)
    }

    /// `2026-11-29`.
    pub(crate) fn label(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.date)
    }

    /// Days since 1970-01-01 (the civil calendar, 0 time zone).
    fn number(self) -> i64 {
        let month = i64::from(self.month);
        let year = i64::from(self.year) - i64::from(month <= 2);
        let era = year.div_euclid(400);
        let year_of_era = year - era * 400;
        let shifted = if month > 2 { month - 3 } else { month + 9 };
        let day_of_year = (153 * shifted + 2) / 5 + i64::from(self.date) - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;

        era * 146_097 + day_of_era - 719_468
    }

    fn from_number(number: i64) -> Day {
        let days = number + 719_468;
        let era = days.div_euclid(146_097);
        let day_of_era = days - era * 146_097;
        let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let shifted = (5 * day_of_year + 2) / 153;
        let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };

        Day {
            year: (year_of_era + era * 400 + i64::from(month <= 2)) as i32,
            month: month as u8,
            date: (day_of_year - (153 * shifted + 2) / 5 + 1) as u8,
        }
    }

    pub(crate) fn plus_days(self, days: i64) -> Day {
        Day::from_number(self.number() + days)
    }

    /// MONTHS on; a day the month lacks (the 31st): its last day.
    pub(crate) fn plus_months(self, months: i32) -> Day {
        let total = self.year * 12 + i32::from(self.month) - 1 + months;
        let (year, month) = (total.div_euclid(12), (total.rem_euclid(12) + 1) as u8);

        Day {
            year,
            month,
            date: self.date.min(month_days(year, month)),
        }
    }

    /// 0: Monday (1970-01-01: a Thursday).
    fn weekday(self) -> i64 {
        (self.number() + 3).rem_euclid(7)
    }
}

/// Unix second `ts` in the local time zone.
fn local_time(ts: u64) -> libc::tm {
    let secs = ts as libc::time_t;

    // SAFETY: localtime_r writes only into TM.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };

    unsafe { libc::localtime_r(&raw const secs, &raw mut tm) };

    tm
}

fn month_days(year: i32, month: u8) -> u8 {
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;

    match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// What a key / click on the picker did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Picked {
    /// The picker stays open.
    Open,
    Day(Day),
    /// 0 date: the field has 0 limit.
    Any,
    Closed,
}

#[derive(Clone, Copy)]
enum Hit {
    Day(Day),
    Months(i32),
    Today,
    Any,
}

/// The popup: 22 columns of calendar in a frame.
const WIDTH: u16 = 24;
/// The month, the weekdays, 6 weeks, today / any.
const ROWS: usize = 9;

pub(crate) struct DatePicker {
    cursor: Day,
    today: Day,
    hits: Vec<(Rect, Hit)>,
    area: Rect,
}

impl DatePicker {
    /// The cursor on PICKED (0 date: on TODAY).
    pub(crate) fn new(picked: Option<Day>, today: Day) -> DatePicker {
        DatePicker {
            cursor: picked.unwrap_or(today),
            today,
            hits: Vec::new(),
            area: Rect::default(),
        }
    }

    pub(crate) fn key(&mut self, key: KeyEvent) -> Picked {
        match key.code {
            KeyCode::Left | KeyCode::Char('h') => self.cursor = self.cursor.plus_days(-1),
            KeyCode::Right | KeyCode::Char('l') => self.cursor = self.cursor.plus_days(1),
            KeyCode::Up | KeyCode::Char('k') => self.cursor = self.cursor.plus_days(-7),
            KeyCode::Down | KeyCode::Char('j') => self.cursor = self.cursor.plus_days(7),
            KeyCode::PageUp => self.cursor = self.cursor.plus_months(-1),
            KeyCode::PageDown => self.cursor = self.cursor.plus_months(1),
            KeyCode::Char('<') => self.cursor = self.cursor.plus_months(-12),
            KeyCode::Char('>') => self.cursor = self.cursor.plus_months(12),
            KeyCode::Char('t') => return Picked::Day(self.today),
            KeyCode::Enter => return Picked::Day(self.cursor),
            KeyCode::Backspace | KeyCode::Delete => return Picked::Any,
            KeyCode::Esc => return Picked::Closed,
            _ => {}
        }

        Picked::Open
    }

    pub(crate) fn mouse(&mut self, event: MouseEvent) -> Picked {
        let at = Position::new(event.column, event.row);

        match event.kind {
            MouseEventKind::ScrollUp if self.area.contains(at) => self.cursor = self.cursor.plus_months(-1),
            MouseEventKind::ScrollDown if self.area.contains(at) => self.cursor = self.cursor.plus_months(1),
            MouseEventKind::Down(MouseButton::Left) => return self.click(at),
            _ => {}
        }

        Picked::Open
    }

    fn click(&mut self, at: Position) -> Picked {
        if !self.area.contains(at) {
            return Picked::Closed;
        }

        match self.hits.iter().find(|(rect, _)| rect.contains(at)) {
            Some((_, Hit::Day(day))) => Picked::Day(*day),
            Some((_, Hit::Today)) => Picked::Day(self.today),
            Some((_, Hit::Any)) => Picked::Any,
            Some(&(_, Hit::Months(months))) => {
                self.cursor = self.cursor.plus_months(months);
                Picked::Open
            }
            None => Picked::Open,
        }
    }

    /// The popup at ANCHOR (its field) inside BOUNDS, LABEL in its frame.
    pub(crate) fn draw(&mut self, frame: &mut Frame, anchor: Rect, bounds: Rect, label: &str) {
        self.hits.clear();
        self.area = Rect::default();

        let Some(area) = dropdown::place(anchor, WIDTH, ROWS, bounds, false) else {
            return;
        };

        let state = dropdown::FrameState {
            up: false,
            down: false,
            active: true,
        };
        let inner = dropdown::frame(frame, area, label, "enter: pick · esc: close", state);

        self.area = area;

        let row = |at: u16| Rect {
            y: inner.y + at,
            height: 1,
            ..inner
        };

        for (at, line) in [self.month_line(row(0)), weekday_line()].into_iter().enumerate() {
            draw_row(frame, row(at as u16), inner, line);
        }

        for week in 0..6 {
            let line = self.week_line(week, row(2 + week as u16));

            draw_row(frame, row(2 + week as u16), inner, line);
        }

        let foot = self.foot_line(row(8));

        draw_row(frame, row(8), inner, foot);
    }

    /// `‹   November 2026   ›`: a click on ‹ › steps the month.
    fn month_line(&mut self, row: Rect) -> Line<'static> {
        let name = format!("{} {}", MONTHS[usize::from(self.cursor.month) - 1], self.cursor.year);
        let room = usize::from(row.width).saturating_sub(4);
        let left = room.saturating_sub(name.width()) / 2;
        let right = room.saturating_sub(name.width() + left);

        self.hits.push((Rect { width: 3, ..row }, Hit::Months(-1)));
        self.hits.push((
            Rect {
                x: row.right().saturating_sub(3),
                width: 3,
                ..row
            },
            Hit::Months(1),
        ));

        Line::from(vec![
            Span::styled(" ‹", theme::accent()),
            Span::raw(" ".repeat(left)),
            Span::styled(name, theme::bold()),
            Span::raw(" ".repeat(right)),
            Span::styled("› ", theme::accent()),
        ])
    }

    /// Week I of the 6 in view (Monday first); the days of the months beside: muted.
    fn week_line(&mut self, week: i64, row: Rect) -> Line<'static> {
        let first = Day { date: 1, ..self.cursor };
        let start = first.plus_days(week * 7 - first.weekday());
        let mut spans = Vec::new();

        for column in 0..7 {
            let day = start.plus_days(column);

            self.hits.push((
                Rect {
                    x: row.x + column as u16 * 3,
                    width: 3,
                    ..row
                },
                Hit::Day(day),
            ));
            spans.push(Span::styled(format!("{:>3}", day.date), self.day_style(day)));
        }

        Line::from(spans)
    }

    /// The cursor: a pill; today: the accent; the days of the months beside: muted.
    fn day_style(&self, day: Day) -> Style {
        match day {
            _ if day == self.cursor => theme::pill().add_modifier(Modifier::BOLD),
            _ if day == self.today => theme::accent_bold(),
            _ if day.month == self.cursor.month => theme::text(),
            _ => theme::muted(),
        }
    }

    /// `t today · ⌫ any`: both take a click.
    fn foot_line(&mut self, row: Rect) -> Line<'static> {
        let today = " t: today ";
        let any = " ⌫: any ";

        self.hits.push((
            Rect {
                width: today.width() as u16,
                ..row
            },
            Hit::Today,
        ));
        self.hits.push((
            Rect {
                x: row.x + today.width() as u16 + 1,
                width: any.width() as u16,
                ..row
            },
            Hit::Any,
        ));

        Line::from(vec![
            Span::styled(today, theme::muted()),
            Span::styled("·", theme::muted()),
            Span::styled(any, theme::muted()),
        ])
    }
}

fn weekday_line() -> Line<'static> {
    Line::styled(" Mo Tu We Th Fr Sa Su", theme::muted())
}

/// LINE on ROW, if the popup's room (INNER) reaches it.
fn draw_row(frame: &mut Frame, row: Rect, inner: Rect, line: Line<'static>) {
    if row.y < inner.bottom() {
        frame.render_widget(Paragraph::new(line), row);
    }
}

#[cfg(test)]
#[path = "date_picker_tests.rs"]
mod tests;
