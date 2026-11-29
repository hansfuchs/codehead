//! How long an agent's open turn still takes: read from the agent's finished turns in the thread.
//! The box of the open turn draws the working wave in its bottom border, the time left right of
//! it.

use super::{Thread, theme};
use crate::ui::thread_card::WAVE;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

/// Columns of the working wave.
const WAVE_COLUMNS: u16 = 3;
/// Columns of the time left right of the wave: ` ~59m 59s`.
const TIME_LEFT: u16 = 9;
/// Boxes thinner than this: the wave alone.
const MIN_BOX: usize = 64;
/// The finished turns the estimate reads (the last ones).
const TURNS: usize = 25;
/// Finished turns longer than the open one that an estimate needs: 1 turn is a guess.
const MIN_LONGER: usize = 2;

/// The turns of 1 agent.
#[derive(Default)]
pub(crate) struct Turns {
    /// The open turn's start (ms).
    started: Option<u64>,
    /// How long the finished turns took (ms), oldest first.
    took: Vec<u64>,
}

/// Where the view draws the wave of an agent at work: the bottom border of its box.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Wave {
    pub row: usize,
    pub col: u16,
    pub color: Color,
    pub agent: String,
    /// Columns kept free for it: the wave alone (3), or the wave and the time left.
    pub room: u16,
}

/// Columns a box of WIDTH keeps free in its bottom border.
pub(super) fn room(width: usize) -> u16 {
    if width >= MIN_BOX {
        WAVE_COLUMNS + TIME_LEFT
    } else {
        WAVE_COLUMNS
    }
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

    /// The ms the open turn of AGENT still takes at NOW: of the finished turns that took longer
    /// than the open one runs by now, the median of what they took from here. None: 0 open turn,
    /// or fewer than `MIN_LONGER` such turns (the open turn is longer than what the thread saw:
    /// 0 number is better than a wrong one).
    pub(crate) fn time_left(&self, agent: &str, now: u64) -> Option<u64> {
        let turns = self.turns.get(agent)?;
        let spent = now.saturating_sub(turns.started?);

        let mut rest: Vec<u64> = turns
            .took
            .iter()
            .rev()
            .take(TURNS)
            .filter(|&&took| took > spent)
            .map(|took| took - spent)
            .collect();

        if rest.len() < MIN_LONGER {
            return None;
        }

        rest.sort_unstable();

        Some(rest[rest.len() / 2])
    }
}

/// WAVE as drawn at TICK and NOW: the working wave, the time left (when the thread's turns
/// give one).
pub(crate) fn bar(thread: &Thread, wave: &Wave, tick: usize, now: u64) -> Line<'static> {
    let moving = Span::styled(WAVE[tick % WAVE.len()], Style::default().fg(wave.color));

    if wave.room < WAVE_COLUMNS + TIME_LEFT {
        return Line::from(moving);
    }

    let left = thread.time_left(&wave.agent, now).map_or_default(time_left);

    Line::from(vec![moving, Span::styled(left, theme::muted())])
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
