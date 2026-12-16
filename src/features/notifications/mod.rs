//! Notifications: what needs the owner on a thread they do not look at.
//!
//! A background poll reads the tail of each open thread's log (only logs that changed) and the
//! remembered PRs of each thread (every 3 min), and keeps the notes that hold now: a resolved
//! state (an answered ask, a blocked agent at work again) drops its note. A note shows while its
//! time is after the thread's seen mark; the thread view moves the mark when the owner has the
//! event on screen for 1 s. The header shows the counts, ctrl+n the list.

use std::time::{Duration, Instant};

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};

use crate::ui::theme;

pub(crate) use crate::domain::notifications::*;

pub(crate) fn is_key(key: &KeyEvent) -> bool {
    crate::infra::config::notifications_key().matches(key)
}

/// The toast instead of an empty panel.
pub(crate) const NONE_UNSEEN: &str = "0 notifications";

#[derive(Default)]
pub(crate) struct Panel {
    pub notes: Vec<Note>,
    cursor: usize,
    rows: Vec<(Rect, usize)>,
    /// The panel and its filters on the last draw, for clicks.
    area: Rect,
    filters: Vec<(Rect, Option<Kind>)>,
    /// The footer after enter on a system note: the command copied.
    copied: String,
    /// ←→: only the notes of this kind show (None: all).
    filter: Option<Kind>,
}

pub(crate) enum Pick {
    /// Keep the panel open.
    Stay,
    Close,
    /// Enter: jump to the note's event in its thread.
    Jump(Note),
}

impl Panel {
    /// None: 0 unseen notes, the host says so (`NONE_UNSEEN`).
    pub(crate) fn open(except: Option<&str>) -> Option<Panel> {
        let notes = unseen(except);

        (!notes.is_empty()).then(|| Panel {
            notes,
            ..Default::default()
        })
    }

    pub(crate) fn key(&mut self, key: KeyEvent) -> Pick {
        let shown = self.shown();

        match key.code {
            KeyCode::Esc => Pick::Close,
            _ if is_key(&key) => Pick::Close,
            KeyCode::Up | KeyCode::Char('k') => self.move_to(self.cursor.saturating_sub(1)),
            KeyCode::Down | KeyCode::Char('j') => self.move_to((self.cursor + 1).min(shown.len().saturating_sub(1))),
            KeyCode::Left | KeyCode::Char('h') => self.step_filter(-1),
            KeyCode::Right | KeyCode::Char('l') => self.step_filter(1),
            KeyCode::Enter => match shown.get(self.cursor) {
                Some(&i) => self.pick(i),
                None => Pick::Stay,
            },
            // x: mark seen without a jump
            KeyCode::Char('x') if !shown.is_empty() => mark_selected_seen(self, &shown),
            _ => Pick::Stay,
        }
    }

    fn move_to(&mut self, cursor: usize) -> Pick {
        self.copied.clear();
        self.cursor = cursor;

        Pick::Stay
    }

    /// The kinds of the notes, most urgent first, each once.
    fn kinds(&self) -> Vec<Kind> {
        let mut kinds: Vec<Kind> = self.notes.iter().map(|note| note.kind).collect();

        kinds.sort();
        kinds.dedup();

        kinds
    }

    /// Indexes of the notes the filter lets through.
    fn shown(&self) -> Vec<usize> {
        (0..self.notes.len())
            .filter(|&i| self.filter.is_none_or(|kind| self.notes[i].kind == kind))
            .collect()
    }

    /// ← (STEP -1) / → (STEP 1): the previous / next filter.
    fn step_filter(&mut self, step: isize) -> Pick {
        if self.kinds().len() < 2 {
            return Pick::Stay;
        }

        self.filter = self.filter_at(step);

        self.move_to(0)
    }

    /// The filter STEP away from the one in use, of `all` + the kinds with a note.
    fn filter_at(&self, step: isize) -> Option<Kind> {
        let filters: Vec<Option<Kind>> = std::iter::once(None)
            .chain(self.kinds().into_iter().map(Some))
            .collect();
        let at = filters.iter().position(|filter| *filter == self.filter).unwrap_or(0) as isize;

        filters[(at + step).rem_euclid(filters.len() as isize) as usize]
    }

    /// A click at AT: the note's jump, the filter; beside the panel: it closes.
    pub(crate) fn click(&mut self, at: ratatui::layout::Position) -> Pick {
        if let Some(&(_, i)) = self.rows.iter().find(|(rect, _)| rect.contains(at)) {
            return self.pick(i);
        }

        if let Some(&(_, filter)) = self
            .filters
            .iter()
            .find(|(rect, filter)| *filter != self.filter && rect.contains(at))
        {
            self.filter = filter;

            return self.move_to(0);
        }

        if self.area.contains(at) {
            Pick::Stay
        } else {
            Pick::Close
        }
    }

    /// Note I picked: a jump to its event; a system note has 0 thread: its command is copied.
    fn pick(&mut self, i: usize) -> Pick {
        let Some(note) = self.notes.get(i) else {
            return Pick::Close;
        };
        if note.kind != Kind::System {
            return Pick::Jump(note.clone());
        }

        self.cursor = self.shown().iter().position(|&shown| shown == i).unwrap_or(0);

        self.copied = if crate::infra::clip::copy(&note.comment) {
            format!(" copied: {} ", note.comment)
        } else {
            format!(" run: {} ", note.comment)
        };

        Pick::Stay
    }

    fn footer(&self) -> String {
        if !self.copied.is_empty() {
            return self.copied.clone();
        }

        let filter = if self.kinds().len() > 1 {
            "←→: filter · "
        } else {
            ""
        };

        let keys = match self.shown().get(self.cursor).map(|&i| &self.notes[i]) {
            Some(note) if note.kind == Kind::System => "enter: copy command · x: dismiss",
            _ => "enter: jump · x: seen",
        };

        format!("↑↓: move · {filter}{keys} · esc: close")
    }

    /// The panel at the top right of AREA, below its 1st row: the filter row (2 kinds or more),
    /// the notes of the filter.
    pub(crate) fn draw(&mut self, frame: &mut Frame, area: Rect) {
        let shown = self.shown();
        let filter_rows = u16::from(self.kinds().len() > 1);
        let width = area.width.saturating_sub(4).min(76);
        let rows = (shown.len().max(1) as u16 * 2).min(area.height.saturating_sub(5 + filter_rows));
        let panel = Rect {
            x: area.right().saturating_sub(width + 1),
            y: area.y + 1,
            width,
            height: rows + 3 + filter_rows,
        };

        theme::dim(frame.buffer_mut(), area);
        frame.render_widget(Clear, panel);
        let block = Block::new()
            .borders(Borders::ALL)
            .border_type(BorderType::Plain)
            .border_style(theme::accent())
            .title(Span::styled(
                format!(" notifications {} ", self.notes.len()),
                theme::accent_bold(),
            ))
            .title_bottom(theme::frame_hints(&self.footer(), panel.width))
            .style(theme::text());
        let inner = block.inner(panel);

        frame.render_widget(block, panel);
        self.rows.clear();
        self.filters.clear();
        self.area = panel;

        if self.notes.is_empty() {
            frame.render_widget(
                Paragraph::new(Span::styled(" 0 notifications", theme::muted())),
                Rect { height: 1, ..inner },
            );
            return;
        }

        if filter_rows > 0 {
            self.draw_filters(frame, Rect { height: 1, ..inner });
        }

        let list = Rect {
            y: inner.y + filter_rows,
            height: inner.height.saturating_sub(filter_rows),
            ..inner
        };

        self.draw_notes(frame, list, &shown);
    }

    /// The filters on ROW, the area of each for a click.
    fn draw_filters(&mut self, frame: &mut Frame, row: Rect) {
        let parts = filter_parts(self, usize::from(row.width));
        let mut x = row.x;
        let mut spans = Vec::new();

        for (span, filter) in parts {
            let width = span.width() as u16;

            self.filters.push((Rect { x, width, ..row }.intersection(row), filter));
            x += width;
            spans.push(span);
        }

        frame.render_widget(Paragraph::new(Line::from(spans)), row);
    }

    /// The notes SHOWN (indexes) in LIST, 2 rows each, scrolled to the cursor.
    fn draw_notes(&mut self, frame: &mut Frame, list: Rect, shown: &[usize]) {
        let fits = (list.height / 2).max(1) as usize;

        self.cursor = self.cursor.min(shown.len().saturating_sub(1));
        let top = self.cursor.saturating_sub(fits - 1);
        let tw = list.width.saturating_sub(2) as usize;

        for (slot, (at, &i)) in shown.iter().enumerate().skip(top).take(fits).enumerate() {
            let row = Rect {
                x: list.x,
                y: list.y + slot as u16 * 2,
                width: list.width,
                height: 2,
            };

            draw_note(frame, row, &self.notes[i], at == self.cursor, tw);
            self.rows.push((row, i));
        }
    }
}

/// The thread view's seen tracker: the newest event ts on screen counts once it stayed 1 s.
#[derive(Default)]
pub(crate) struct Watch {
    pending: Option<(u64, Instant)>,
}

impl Watch {
    /// THREAD shows events up to TS now (None: the bottom, every event). True: a mark moved.
    pub(crate) fn on_screen(&mut self, thread: &str, ts: Option<u64>) {
        let ts = ts.unwrap_or(u64::MAX);

        let Some((pending, at)) = self.pending.filter(|(pending, _)| *pending == ts) else {
            self.pending = Some((ts, Instant::now()));
            return;
        };
        if at.elapsed() < Duration::from_secs(1) {
            return;
        }

        if ts == u64::MAX {
            mark_all_seen(thread);
        } else {
            mark_seen(thread, ts);
        }

        self.pending = Some((pending, at));
    }
}

#[cfg(test)]
#[path = "notifications_tests.rs"]
mod tests;

pub(crate) use crate::ui::notification_badge::{badge, width};

#[cfg(test)]
use std::path::PathBuf;

fn draw_note(frame: &mut Frame, row: Rect, note: &Note, cur: bool, tw: usize) {
    if cur {
        frame.render_widget(
            Paragraph::new("").style(Style::default().bg(theme::pal().surface0)),
            row,
        );
    }

    let when = crate::ui::thread_card::ago(note.ts);
    let head = format!("{} {} ", note.kind.icon(), note.kind.label());
    let room = tw.saturating_sub(head.chars().count() + when.chars().count() + 3);
    let l1 = Line::from(vec![
        Span::styled(
            format!(" {head}"),
            Style::default().fg(note.kind.color()).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            crate::ui::thread_card::fit(&note.title, room),
            if cur { theme::bold() } else { theme::text() },
        ),
        Span::styled(format!(" · {when}"), theme::muted()),
    ]);
    let l2 = Line::from(Span::styled(
        format!("   {}", crate::ui::thread_card::fit(&note.text, tw.saturating_sub(2))),
        theme::muted(),
    ));

    frame.render_widget(Paragraph::new(vec![l1, l2]), row);
}

/// ` all 5 · question 2 · done 3`: the filters, the one in use in the accent. Wider than WIDTH:
/// ` ← question 2 →` only. Each part with the filter a click on it picks (a ` · `: the one in use).
fn filter_parts(panel: &Panel, width: usize) -> Vec<(Span<'static>, Option<Kind>)> {
    let count = |kind: Kind| panel.notes.iter().filter(|note| note.kind == kind).count();
    let style = |on: bool| if on { theme::accent_bold() } else { theme::muted() };
    let all = Span::styled(format!(" all {}", panel.notes.len()), style(panel.filter.is_none()));
    let mut parts = vec![(all, None)];

    for kind in panel.kinds() {
        let label = format!("{} {}", kind.label(), count(kind));

        parts.push((Span::styled(" · ", theme::muted()), panel.filter));
        parts.push((Span::styled(label, style(panel.filter == Some(kind))), Some(kind)));
    }

    if parts.iter().map(|(span, _)| span.width()).sum::<usize>() <= width {
        return parts;
    }

    let now = match panel.filter {
        Some(kind) => format!("{} {}", kind.label(), count(kind)),
        None => format!("all {}", panel.notes.len()),
    };

    vec![
        (Span::styled(" ← ", theme::muted()), panel.filter_at(-1)),
        (Span::styled(now, theme::accent_bold()), panel.filter),
        (Span::styled(" →", theme::muted()), panel.filter_at(1)),
    ]
}

/// X on the cursor's note of SHOWN (indexes, 1 at least): seen. The last note of the filter's
/// kind: all kinds show again.
fn mark_selected_seen(panel: &mut Panel, shown: &[usize]) -> Pick {
    let at = panel.cursor.min(shown.len() - 1);
    let note = panel.notes.remove(shown[at]);

    // this note only: the thread's other notes (a pending ask) stay
    dismiss(&note);

    if panel.shown().is_empty() {
        panel.filter = None;
    }

    panel.cursor = at.min(panel.shown().len().saturating_sub(1));

    if panel.notes.is_empty() {
        Pick::Close
    } else {
        Pick::Stay
    }
}
