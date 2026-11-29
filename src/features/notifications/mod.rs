//! Notifications: what needs the owner on a thread they do not look at.
//!
//! A background poll reads the tail of each open thread's log (only logs that changed) and the
//! remembered PRs of each thread (every 3 min), and keeps the notes that hold now: a resolved
//! state (an answered ask, a blocked agent at work again) drops its note. A note shows while its
//! time is after the thread's seen mark; the thread view moves the mark when the owner has the
//! event on screen for 1 s. The header shows the counts, ctrl+n the list.

use std::time::{Duration, Instant};

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};

use crate::ui::theme;

pub(crate) use crate::domain::notifications::*;

pub(crate) fn is_key(key: &KeyEvent) -> bool {
    key.code == KeyCode::Char('n') && key.modifiers == KeyModifiers::CONTROL
}

#[derive(Default)]
pub(crate) struct Panel {
    pub notes: Vec<Note>,
    cursor: usize,
    rows: Vec<(Rect, usize)>,
    /// The footer after enter on a system note: the command copied.
    copied: String,
}

pub(crate) enum Pick {
    /// Keep the panel open.
    Stay,
    Close,
    /// Enter: jump to the note's event in its thread.
    Jump(Note),
}

impl Panel {
    pub(crate) fn open(except: Option<&str>) -> Panel {
        Panel {
            notes: unseen(except),
            ..Default::default()
        }
    }

    pub(crate) fn key(&mut self, key: KeyEvent) -> Pick {
        let count = self.notes.len();

        match key.code {
            KeyCode::Esc => Pick::Close,
            _ if is_key(&key) => Pick::Close,
            KeyCode::Up | KeyCode::Char('k') => {
                self.copied.clear();
                self.cursor = self.cursor.saturating_sub(1);
                Pick::Stay
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.copied.clear();
                self.cursor = (self.cursor + 1).min(count.saturating_sub(1));
                Pick::Stay
            }
            KeyCode::Enter => self.pick(self.cursor),
            // x: mark seen without a jump
            KeyCode::Char('x') if count > 0 => mark_selected_seen(self, count),
            _ => Pick::Stay,
        }
    }

    /// A click at AT: the note's jump.
    pub(crate) fn click(&mut self, at: ratatui::layout::Position) -> Pick {
        match self.rows.iter().find(|(rect, _)| rect.contains(at)) {
            Some(&(_, i)) => self.pick(i),
            None => Pick::Close,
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

        self.cursor = i;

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

        match self.notes.get(self.cursor) {
            Some(note) if note.kind == Kind::System => " ↑↓ move · enter copy command · x dismiss · esc close ".into(),
            _ => " ↑↓ move · enter jump · x seen · esc close ".into(),
        }
    }

    /// The panel at the top right of AREA, below its 1st row.
    pub(crate) fn draw(&mut self, frame: &mut Frame, area: Rect) {
        let width = area.width.saturating_sub(4).min(76);
        let rows = (self.notes.len().max(1) as u16 * 2).min(area.height.saturating_sub(5));
        let panel = Rect {
            x: area.right().saturating_sub(width + 1),
            y: area.y + 1,
            width,
            height: rows + 3,
        };

        frame.render_widget(Clear, panel);
        let block = Block::new()
            .borders(Borders::ALL)
            .border_type(BorderType::Plain)
            .border_style(theme::accent())
            .title(Span::styled(
                format!(" notifications {} ", self.notes.len()),
                theme::accent_bold(),
            ))
            .title_bottom(Span::styled(self.footer(), theme::muted()))
            .style(theme::text());
        let inner = block.inner(panel);

        frame.render_widget(block, panel);
        self.rows.clear();

        if self.notes.is_empty() {
            frame.render_widget(
                Paragraph::new(Span::styled(" 0 notifications", theme::muted())),
                Rect { height: 1, ..inner },
            );
            return;
        }

        let fits = (inner.height / 2).max(1) as usize;

        self.cursor = self.cursor.min(self.notes.len() - 1);
        let top = self.cursor.saturating_sub(fits - 1);
        let tw = inner.width.saturating_sub(2) as usize;

        for (slot, (i, note)) in self.notes.iter().enumerate().skip(top).take(fits).enumerate() {
            let y = inner.y + slot as u16 * 2;
            let row = Rect {
                x: inner.x,
                y,
                width: inner.width,
                height: 2,
            };
            let cur = i == self.cursor;

            draw_note(frame, row, note, cur, tw);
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

fn mark_selected_seen(panel: &mut Panel, count: usize) -> Pick {
    let note = panel.notes.remove(panel.cursor.min(count - 1));

    // this note only: the thread's other notes (a pending ask) stay
    dismiss(&note);
    panel.cursor = panel.cursor.min(panel.notes.len().saturating_sub(1));

    if panel.notes.is_empty() {
        Pick::Close
    } else {
        Pick::Stay
    }
}
