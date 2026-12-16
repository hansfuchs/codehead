//! How long an agent's open turn still takes: read from the agent's finished turns in the thread.
//! The box of the open turn draws the working wave in its name row, the time left right of it.

use super::{Thread, theme};
use crate::ui::thread_card::WAVE;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

/// Columns of the working wave.
const WAVE_COLUMNS: u16 = 3;
/// The word right of the wave: motion alone does not say what it stands for.
const WORD: &str = " working";
const WORD_COLUMNS: u16 = WORD.len() as u16;
/// Columns of the time left right of the word: ` ~59m 59s left`.
const TIME_LEFT: u16 = 14;
/// Boxes thinner than this: the wave and the word.
const MIN_BOX: usize = 64;
/// Boxes thinner than this: the wave alone.
const MIN_WORD_BOX: usize = 40;
/// The finished turns the estimate reads (the last ones).
const TURNS: usize = 25;
/// Finished turns longer than the open one that an estimate needs: 1 turn is a guess.
const MIN_LONGER: usize = 2;
/// The ms an open turn runs before the time spent stands in for its time left: a guess from 1 s
/// flickers.
const GUESS_FROM: u64 = 10_000;

/// The turns of 1 agent.
#[derive(Default)]
pub(crate) struct Turns {
    /// The open turn's start (ms).
    started: Option<u64>,
    /// How long the finished turns took (ms), oldest first.
    took: Vec<u64>,
}

/// Where the view draws the wave of an agent at work: the name row of its box.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Wave {
    pub row: usize,
    pub col: u16,
    pub color: Color,
    pub agent: String,
    /// Columns kept free for it: the wave alone (3), with the word, with the time left too.
    pub room: u16,
    /// The box's style: the columns the time left leaves free.
    pub border: Style,
}

/// Columns a box of WIDTH keeps free in its name row.
pub(super) fn room(width: usize) -> u16 {
    match width {
        ..MIN_WORD_BOX => WAVE_COLUMNS,
        MIN_WORD_BOX..MIN_BOX => WAVE_COLUMNS + WORD_COLUMNS,
        MIN_BOX.. => WAVE_COLUMNS + WORD_COLUMNS + TIME_LEFT,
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
    /// than the open one runs by now (AGENT's, else every agent's of the thread), the median of
    /// what they took from here. Fewer than `MIN_LONGER` such turns (a 1st turn, or one longer
    /// than any the thread saw): the time spent so far, from `GUESS_FROM` on. Turn times have a
    /// long tail: a turn that ran 4 min runs about as long again. None: 0 open turn.
    pub(crate) fn time_left(&self, agent: &str, now: u64) -> Option<u64> {
        let turns = self.turns.get(agent)?;
        let spent = now.saturating_sub(turns.started?);
        let everyone = self.turns.values().flat_map(|turns| last(&turns.took));

        rest(last(&turns.took), spent)
            .or_else(|| rest(everyone, spent))
            .or_else(|| (spent >= GUESS_FROM).then_some(spent))
    }
}

/// The last `TURNS` of TOOK.
fn last(took: &[u64]) -> impl Iterator<Item = &u64> {
    took.iter().rev().take(TURNS)
}

/// The median rest of the turns of TOOK longer than SPENT; None: fewer than `MIN_LONGER`.
fn rest<'turns>(took: impl Iterator<Item = &'turns u64>, spent: u64) -> Option<u64> {
    let mut rest: Vec<u64> = took.filter(|&&took| took > spent).map(|took| took - spent).collect();
    if rest.len() < MIN_LONGER {
        return None;
    }

    rest.sort_unstable();

    Some(rest[rest.len() / 2])
}

/// WAVE as drawn at TICK and NOW: the working wave, `working`, the time left (when the thread's
/// turns give one), the box's bg on to the gap column right of the room (wide boxes: `room` + 1 columns).
pub(crate) fn bar(thread: &Thread, wave: &Wave, tick: usize, now: u64) -> Line<'static> {
    let moving = Span::styled(WAVE[tick % WAVE.len()], Style::default().fg(wave.color));

    if wave.room < WAVE_COLUMNS + WORD_COLUMNS {
        return Line::from(moving);
    }

    let left = thread
        .time_left(&wave.agent, now)
        .filter(|_| wave.room >= WAVE_COLUMNS + WORD_COLUMNS + TIME_LEFT)
        .map_or_default(time_left);
    let free = usize::from(wave.room - WAVE_COLUMNS - WORD_COLUMNS).saturating_sub(left.chars().count());

    // the free columns and the gap after them, in the box's bg
    let rule = crate::ui::padding::spaces(free + 1);

    Line::from(vec![
        moving,
        Span::styled(WORD, theme::muted()),
        Span::styled(left, theme::muted()),
        Span::styled(rule, wave.border),
    ])
}

/// ` ~45s left`, ` ~3m 05s left`, ` ~1h 12m left`.
fn time_left(ms: u64) -> String {
    let seconds = ms.div_ceil(1000);

    match seconds {
        0..60 => format!(" ~{seconds}s left"),
        60..3600 => format!(" ~{}m {:02}s left", seconds / 60, seconds % 60),
        _ => format!(" ~{}h {:02}m left", seconds / 3600, seconds % 3600 / 60),
    }
}

#[cfg(test)]
#[path = "chat_progress_tests.rs"]
mod tests;
