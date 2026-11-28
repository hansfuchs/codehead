//! How far an agent's turn is: the share done and the time left, read from the agent's finished
//! turns in the thread (their median). The box of the agent's open turn draws both in its
//! bottom border: a bar (at least the working wave), the time left right of it.

use super::{Thread, theme};
use crate::ui::thread_card::WAVE;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

/// Columns of the bar.
const BAR: u16 = 24;
/// Columns of the time left right of the bar: ` ~59m 59s`.
const TIME_LEFT: u16 = 9;
/// Boxes thinner than this: the wave alone.
const MIN_BOX: usize = 64;
/// A turn with 0 finished turn before it (ms): the 1st estimate.
const FIRST_TURN: u64 = 120_000;
/// The finished turns the estimate reads (the last ones).
const TURNS: usize = 9;
/// A turn longer than its estimate: the bar stays at this share, the estimate grows.
const MOST: f64 = 0.9;
/// The bar's shades, 1 step per tick (the wave: 3 cells of it).
const SHADES: [&str; 4] = ["░", "▒", "▓", "▒"];

/// The turns of 1 agent.
#[derive(Default)]
pub(crate) struct Turns {
    /// The open turn's start (ms).
    started: Option<u64>,
    /// How long the finished turns took (ms), oldest first.
    took: Vec<u64>,
}

/// Where the view draws the progress of an agent at work: the bottom border of its box.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Wave {
    pub row: usize,
    pub col: u16,
    pub color: Color,
    pub agent: String,
    /// Columns kept free for it: the wave alone (3), or the bar and the time left.
    pub room: u16,
}

/// Columns a box of WIDTH keeps free in its bottom border.
pub(super) fn room(width: usize) -> u16 {
    if width >= MIN_BOX { BAR + TIME_LEFT } else { 3 }
}

impl Thread {
    pub(super) fn turn_starts(&mut self, agent: &str, now: u64) {
        self.turns.entry(agent.to_owned()).or_default().started = Some(now);
    }

    /// The turn of AGENT ends at NOW. COUNTS: it ran to its end (0 error, 0 interrupt).
    pub(super) fn turn_ends(&mut self, agent: &str, now: u64, counts: bool) {
        let Some(turns) = self.turns.get_mut(agent) else {
            return;
        };

        let Some(started) = turns.started.take() else {
            return;
        };

        if counts {
            turns.took.push(now.saturating_sub(started));
        }
    }

    /// The open turn of AGENT at NOW: its share done (0..1), the ms left.
    pub(crate) fn progress(&self, agent: &str, now: u64) -> Option<(f64, u64)> {
        let turns = self.turns.get(agent)?;
        let spent = now.saturating_sub(turns.started?);
        let mut last: Vec<u64> = turns.took.iter().rev().take(TURNS).copied().collect();

        last.sort_unstable();

        let median = last.get(last.len() / 2).copied().unwrap_or(FIRST_TURN).max(1);
        let estimate = (median as f64).max(spent as f64 / MOST);

        Some((spent as f64 / estimate, (estimate - spent as f64) as u64))
    }
}

/// WAVE as drawn at TICK and NOW: the bar (its done part moves as the wave), the time left.
pub(crate) fn bar(thread: &Thread, wave: &Wave, tick: usize, now: u64) -> Line<'static> {
    let color = Style::default().fg(wave.color);

    if wave.room < BAR + TIME_LEFT {
        return Line::from(Span::styled(WAVE[tick % WAVE.len()], color));
    }

    // 0 open turn (its subagents still run): the wave's 3 cells, 0 time
    let (share, left) = thread
        .progress(&wave.agent, now)
        .map_or((0.0, None), |(share, left)| (share, Some(left)));
    let done = ((share * f64::from(BAR)).round() as usize).clamp(3, usize::from(BAR));
    let moving: String = (0..done).map(|i| SHADES[(i + tick) % SHADES.len()]).collect();

    Line::from(vec![
        Span::styled(moving, color),
        Span::styled("┄".repeat(usize::from(BAR) - done), theme::line()),
        Span::styled(left.map_or_default(time_left), theme::muted()),
    ])
}

/// ` ~45s`, ` ~3m 05s`, ` ~1h 12m`.
fn time_left(ms: u64) -> String {
    let seconds = ms.div_ceil(1000);

    match seconds {
        0..60 => format!(" ~{seconds}s"),
        60..3600 => format!(" ~{}m {:02}s", seconds / 60, seconds % 60),
        _ => format!(" ~{}h {:02}m", seconds / 3600, seconds % 3600 / 60),
    }
}

#[cfg(test)]
#[path = "chat_progress_tests.rs"]
mod tests;
