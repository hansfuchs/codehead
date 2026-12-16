//! The "commit thread" / "commit all" (changes view) row above the prompt: what runs (the check, staging, the message draft) and for
//! how long; a click opens its details (the steps, the check's live output). An ended ship stays
//! until the next ship, a commit or `d`.

use crate::domain::ship_status::{self, End, Status, Step};
use crate::ui::theme;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    text::Line,
    widgets::{Clear, Paragraph},
};

/// What a key or click asks of the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    None,
    /// The drafted message: show the changes view.
    Changes,
}

#[derive(Default)]
pub(crate) struct ShipRow {
    thread: String,
    status: Option<Status>,
    open: bool,
    scroll: usize,
    bar: Rect,
    popup: Rect,
    hover: bool,
    /// The scroll follows the output's end until the owner scrolls up.
    pinned: bool,
}

impl ShipRow {
    pub(crate) fn new(thread: &str) -> Self {
        Self {
            thread: thread.to_string(),
            status: ship_status::get(thread),
            pinned: true,
            ..Default::default()
        }
    }

    /// The thread's ship state again. True: the row changed.
    pub(crate) fn tick(&mut self) -> bool {
        let fresh = ship_status::get(&self.thread);
        let changed = fresh.as_ref().map(Status::summary) != self.status.as_ref().map(Status::summary)
            || fresh.as_ref().map(|status| status.output.len())
                != self.status.as_ref().map(|status| status.output.len());

        self.status = fresh;

        if self.status.is_none() {
            self.open = false;
        }

        changed
    }

    /// A ship runs: its row animates.
    pub(crate) fn active(&self) -> bool {
        self.status.as_ref().is_some_and(Status::running)
    }

    /// Rows: 0 (0 ship), 1 (the row), or the row + the open box (at most MAX).
    pub(crate) fn rows(&self, width: u16, max: u16) -> u16 {
        let Some(status) = &self.status else { return 0 };

        if !self.open {
            return 1;
        }

        (1 + 2 + detail_lines(status, width.saturating_sub(2).max(1) as usize).len() as u16).min(max.max(1))
    }

    pub(crate) fn key(&mut self, key: KeyEvent) -> Option<Act> {
        if !self.open {
            return None;
        }

        match key.code {
            KeyCode::Esc => self.open = false,
            KeyCode::Up => self.scroll_up(1),
            KeyCode::PageUp => self.scroll_up(5),
            KeyCode::Down => self.scroll += 1,
            KeyCode::PageDown => self.scroll += 5,
            KeyCode::End => self.pinned = true,
            KeyCode::Home => {
                self.scroll = 0;
                self.pinned = false;
            }
            KeyCode::Enter if self.drafted() => {
                self.open = false;
                return Some(Act::Changes);
            }
            KeyCode::Char('d') if key.modifiers.is_empty() => self.dismiss(),
            // another key: the box closes, the key goes on
            _ => {
                self.open = false;
                return None;
            }
        }

        Some(Act::None)
    }

    pub(crate) fn mouse(&mut self, event: MouseEvent) -> bool {
        let at = Position::new(event.column, event.row);

        self.hover = self.bar.contains(at);

        if matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) && self.bar.contains(at) {
            self.open = !self.open;
            self.pinned = true;
            return true;
        }

        if !(self.open && self.popup.contains(at)) {
            return false;
        }

        match event.kind {
            MouseEventKind::ScrollDown => self.scroll += 1,
            MouseEventKind::ScrollUp => self.scroll_up(1),
            _ => {}
        }

        true
    }

    /// AREA: the ship area (`rows`): the open box on top, the row at the bottom.
    pub(crate) fn render(&mut self, frame: &mut Frame, area: Rect, tick: usize) {
        self.bar = Rect::default();
        self.popup = Rect::default();

        let Some(status) = self.status.clone() else { return };

        if area.is_empty() {
            return;
        }

        self.bar = Rect {
            y: area.bottom() - 1,
            height: 1,
            ..area
        };
        frame.render_widget(Clear, self.bar);
        frame.render_widget(
            Paragraph::new(bar_text(&status, self.open, tick)).style(self.bar_style(&status)),
            self.bar,
        );

        if !self.open || area.height < 4 {
            return;
        }

        self.popup = Rect {
            height: area.height - 1,
            ..area
        };

        let hint = if self.drafted() {
            " enter: changes · d: dismiss · esc: close "
        } else {
            " ↑↓: scroll · end: follow · d: dismiss · esc: close "
        };

        let inner = super::popup::draw_frame(frame, self.popup, " ship ", hint);
        let lines = detail_lines(&status, inner.width.max(1) as usize);

        if self.pinned {
            self.scroll = usize::MAX;
        }

        super::popup::draw_lines(frame, inner, lines, &mut self.scroll, theme::text());
    }

    fn bar_style(&self, status: &Status) -> ratatui::style::Style {
        let style = match &status.ended {
            None | Some((_, End::Drafted(_) | End::Committed(_))) => theme::accent(),
            Some(_) => theme::fg(theme::pal().error()),
        };

        if self.hover {
            style.bg(theme::pal().surface1)
        } else {
            style
        }
    }

    fn scroll_up(&mut self, rows: usize) {
        self.scroll = self.scroll.saturating_sub(rows);
        self.pinned = false;
    }

    fn drafted(&self) -> bool {
        self.status
            .as_ref()
            .is_some_and(|status| matches!(status.ended, Some((_, End::Drafted(_)))))
    }

    /// `d`: an ended ship's row goes.
    fn dismiss(&mut self) {
        ship_status::clear(&self.thread);
        self.tick();
    }
}

fn bar_text(status: &Status, open: bool, tick: usize) -> String {
    let mark = match &status.ended {
        None => ["◐", "◓", "◑", "◒"][tick % 4],
        Some((_, End::Drafted(_) | End::Committed(_))) => "✓",
        Some(_) => "✗",
    };

    let last = status
        .output
        .last()
        .filter(|_| status.running() && status.step == Step::Check)
        .map_or_default(|line| format!(" · {}", line.trim()));
    let hint = if open { "click: close" } else { "click: details" };

    format!("{mark} {}{last} · {hint}", status.summary())
}

/// The open box: 1 row per step (done, now, to come), then the check's output.
fn detail_lines(status: &Status, width: usize) -> Vec<Line<'static>> {
    let now = status.step;
    let failed = status
        .ended
        .as_ref()
        .is_some_and(|(_, end)| !matches!(end, End::Drafted(_) | End::Committed(_)));
    let mut out = Vec::new();

    for step in [Step::Check, Step::Stage, Step::Draft] {
        let (mark, style) = step_mark(step, now, status.running(), failed);

        let label = if step == Step::Check {
            format!("{mark} check: {}", status.check)
        } else {
            format!("{mark} {}", step.label())
        };

        out.push(Line::styled(super::popup::truncate(label, width), style));
    }

    if let Some((_, End::Broke(error))) = &status.ended {
        out.push(Line::raw(""));
        out.push(Line::styled(error.clone(), theme::fg(theme::pal().error())));
    }

    if !status.output.is_empty() {
        out.push(Line::raw(""));
    }

    for line in &status.output {
        let line: String = line
            .chars()
            .map(|character| if character.is_control() { ' ' } else { character })
            .collect();

        out.push(Line::styled(super::popup::truncate(line, width), theme::muted()));
    }

    out
}

fn step_mark(step: Step, now: Step, running: bool, failed: bool) -> (&'static str, ratatui::style::Style) {
    let order = |step: Step| step as u8;

    if order(step) < order(now) || (!running && !failed) {
        ("✓", theme::fg(theme::pal().success()))
    } else if step == now && running {
        ("›", theme::accent_bold())
    } else if step == now {
        ("✗", theme::fg(theme::pal().error()))
    } else {
        ("·", theme::muted())
    }
}

#[cfg(test)]
#[path = "activity_rows_ship_tests.rs"]
mod tests;
