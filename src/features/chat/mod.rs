//! The thread as the view shows it: the event log folded into items (messages, tool runs, asks),
//! then drawn as rows of a width. Tool calls of an agent between 2 of its messages are 1 run:
//! 1 row, opened by a click or ctrl+. → o (all).

pub(crate) mod chat_search;

pub(crate) mod ask;

use std::collections::{HashMap, HashSet};
use std::path::Path;

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use serde_json::Value;

use crate::engine::store::{Event, Kind};
use crate::features::chat::ask::Picker;
use crate::ui::markdown::{self, Row};
use crate::ui::theme;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

#[derive(Clone, Debug)]
pub(crate) struct Call {
    pub id: String,
    pub name: String,
    pub input: Value,
    /// (ok, output) once the result came.
    pub output: Option<(bool, String)>,
    /// What the call is, how it ended: read 1 time per output (`kinds`).
    pub(crate) facts: kinds::Facts,
}

#[derive(Clone, Debug)]
pub(crate) enum Item {
    /// FROM `owner` or an agent, to agents.
    Prompt {
        from: String,
        to: Vec<String>,
        text: String,
        ts: u64,
    },
    /// Agent text; THOUGHTS: the agent's thoughts right before it (KEY: their fold, 0: none).
    Text {
        agent: String,
        text: String,
        ts: u64,
        thoughts: Vec<String>,
        key: usize,
    },
    /// Tool calls of an agent between 2 of its messages; THOUGHTS: (calls before it, text).
    Run {
        agent: String,
        key: usize,
        calls: Vec<Call>,
        start: u64,
        end: u64,
        thoughts: Vec<(usize, String)>,
    },
    Note {
        agent: String,
        text: String,
        color: Color,
    },
    /// The end of a turn of AGENT moved REFS of other work, or changed LATER, what runs as the owner
    /// later (`Kind::Guard`).
    Guard {
        agent: String,
        refs: Vec<crate::engine::store::MovedRef>,
        later: Vec<String>,
    },
    /// AGENT got the edits of others since its last turn: TEXT drawn as 1 row (cut with …).
    Edits {
        agent: String,
        text: String,
    },
    /// The owner's shell command (`!` in the prompt): its output, its exit code.
    Shell {
        command: String,
        output: String,
        code: i32,
        ts: u64,
        dir: Option<String>,
    },
    /// An answered ask: what AGENT asked (QUESTION), the owner's ANSWER (allow false: declined /
    /// denied). ASKED, TS: the times of the ask and of the answer.
    Settled {
        agent: String,
        question: String,
        answer: String,
        allow: bool,
        permission: bool,
        asked: u64,
        ts: u64,
    },
    /// A subagent of AGENT (its master) ended: its report (done / failed) or why it ended (lost,
    /// stopped); a message of the master. SUB: its index in `Thread::subs`; KEY: the fold of a
    /// long report.
    Sub {
        agent: String,
        sub: usize,
        ts: u64,
        key: usize,
    },
    /// A sub-thread (`>sub`) ended: a message of AGENT (its agent) tagged `subthread`. STATE
    /// `done`: TEXT its result (its last message); `failed` / `stopped`: TEXT why. TITLE: its task.
    Kid {
        agent: String,
        title: String,
        state: String,
        text: String,
        ts: u64,
    },
}

#[derive(Default)]
pub(crate) struct Thread {
    pub items: Vec<Item>,
    pub asks: Vec<Ask>,
    /// Agents in a turn now.
    pub busy: HashSet<String>,
    /// Agents whose spawn waits on the sandbox's $HOME scan (`Kind::Scan`).
    pub scanning: HashSet<String>,
    /// Per agent: last status (state, note).
    pub status: HashMap<String, (String, String)>,
    /// Per agent: model of the last session.
    pub models: HashMap<String, String>,
    /// Open run index per agent (in items).
    open_run: HashMap<String, usize>,
    runs: usize,
    /// Per agent: thoughts not placed yet (the next tool call or message takes them).
    pending: HashMap<String, Vec<String>>,
    /// Fold keys of the messages with thoughts.
    thought_keys: usize,
    /// The subagents of the agents, in start order.
    pub subs: Vec<Sub>,
    /// Per agent stopped on a usage limit: when the host resumes it (unix ms).
    pub resumes: HashMap<String, u64>,
    /// Per agent: its open turn's start, how long its finished turns took.
    turns: HashMap<String, progress::Turns>,
    /// The checks that failed in the thread, by 1st failure: failed, or fixed since.
    pub checks: Vec<Check>,
    /// The lowest item changed in place (or 0: state the rows read) since the last draw: a draw
    /// keeps the earlier turns' rows (`prefix`) only below it. Appends change 0 item.
    pub(crate) touched: std::cell::Cell<usize>,
    /// The items logged so far; items past them are the view's own for 1 draw (live text, sends).
    pub(crate) logged: usize,
}

/// What a row of the stream does on a click.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Hit {
    Run(usize),
    /// Pick up of lost subagent I (index in `Thread::subs`).
    PickUp(usize),
    /// The thoughts above message KEY.
    Thought(usize),
    /// Choice I of the open ask.
    Choice(usize),
}

/// What is open in the stream: runs (`ALL_RUNS`: every run), thoughts (`ALL_THOUGHTS`: every one).
#[derive(Clone, Copy)]
pub(crate) struct Fold<'a> {
    pub runs: &'a HashSet<usize>,
    pub all_runs: bool,
    pub thoughts: Thoughts,
    pub open_thoughts: &'a HashSet<usize>,
    pub all_thoughts: bool,
}

impl Fold<'_> {
    fn run(&self, key: usize) -> bool {
        self.all_runs || self.runs.contains(&key)
    }

    /// The mark before run KEY: `▾` open, `◦` RUNNING, else `▸`.
    fn run_mark(&self, key: usize, running: bool) -> &'static str {
        if self.run(key) {
            "▾ "
        } else if running {
            "◦ "
        } else {
            "▸ "
        }
    }

    /// The thoughts above message KEY: open.
    fn thought(&self, key: usize) -> bool {
        self.thoughts == Thoughts::Open || self.all_thoughts || self.open_thoughts.contains(&key)
    }
}

/// The drawn stream: rows, the clickable ones.
#[derive(Default)]
pub(crate) struct Drawn {
    /// Where the earlier turns end (`prefix`): the next frame keeps the rows up to there.
    pub(crate) resume: Option<prefix::Resume>,
    pub rows: Vec<Row>,
    pub hits: HashMap<usize, Hit>,
    /// The body rows of a section (an open run, a long report): a click on them toggles the
    /// section on release, so a drag over them still selects text.
    pub bodies: HashMap<usize, Hit>,
    /// Where the view draws the progress of an agent at work (bubbles: its box's bottom border).
    pub waves: Vec<Wave>,
    /// Per item: its 1st row (the scroll anchor of a view scrolled back).
    pub starts: Vec<usize>,
}

impl Drawn {
    /// The rows from FROM to the end: the body of the section HIT.
    pub(crate) fn body(&mut self, from: usize, hit: Hit) {
        for i in from..self.rows.len() {
            self.bodies.insert(i, hit);
        }
    }

    /// What a click on ROW toggles: its own hit, else the section of its body.
    pub(crate) fn section_hit(&self, row: usize) -> Option<&Hit> {
        self.hits.get(&row).or_else(|| self.bodies.get(&row))
    }

    /// Section HIT (its head and its body): its 1st row, how many rows.
    pub(crate) fn section_rows(&self, hit: Hit) -> Option<(usize, usize)> {
        let mut rows: Vec<usize> = self
            .hits
            .iter()
            .chain(self.bodies.iter())
            .filter(|(_, of)| **of == hit)
            .map(|(row, _)| *row)
            .collect();

        rows.sort_unstable();
        rows.dedup();

        Some((*rows.first()?, rows.len()))
    }

    /// The rows (first, last) of the section around ROW: its rows in a row with the same hit.
    pub(crate) fn section(&self, row: usize) -> Option<(usize, usize)> {
        let hit = self.section_hit(row)?;
        let same = |i: usize| self.section_hit(i) == Some(hit);
        let mut first = row;
        let mut last = row;

        while first > 0 && same(first - 1) {
            first -= 1;
        }

        while same(last + 1) {
            last += 1;
        }

        Some((first, last))
    }

    /// A copy with only the rows of the items KEEP takes: a hidden item keeps its index (0 rows),
    /// so hits, folds and jumps by item stay valid. 0 `resume`: the full draw is the one to reuse.
    pub(crate) fn only(&self, keep: impl Fn(usize) -> bool) -> Drawn {
        let total = self.rows.len();
        let mut new_row = vec![None; total];
        let mut only = Drawn::default();

        for item in 0..self.starts.len() {
            let kept = self.item_rows(item, &keep);

            only.starts.push(only.rows.len());
            new_row[kept.clone()]
                .iter_mut()
                .zip(only.rows.len()..)
                .for_each(|(at, row)| *at = Some(row));
            only.rows.extend_from_slice(&self.rows[kept]);
        }

        let moved = |rows: &HashMap<usize, Hit>| {
            rows.iter()
                .filter_map(|(row, hit)| Some((new_row.get(*row).copied().flatten()?, *hit)))
                .collect()
        };

        only.hits = moved(&self.hits);
        only.bodies = moved(&self.bodies);

        only.waves = self
            .waves
            .iter()
            .filter_map(|wave| {
                Some(Wave {
                    row: new_row.get(wave.row).copied().flatten()?,
                    ..wave.clone()
                })
            })
            .collect();

        only
    }

    /// The rows of ITEM, 0 if KEEP leaves it out.
    fn item_rows(&self, item: usize, keep: &impl Fn(usize) -> bool) -> std::ops::Range<usize> {
        let first = self.starts[item];

        if !keep(item) {
            return first..first;
        }

        first..self.starts.get(item + 1).copied().unwrap_or(self.rows.len())
    }
}

/// Colors of the agents (name → color).
pub(crate) type Colors = HashMap<String, Color>;

/// Draw T at WIDTH in LOOK. FOLD: what is open (runs, thoughts). `ASK_AT`: the choice under the
/// cursor of the 1st open ask; PICKS: its picked choices (multi).
#[cfg(test)]
pub(crate) fn draw(
    thread: &Thread,
    look: Look,
    width: u16,
    colors: &Colors,
    roster: &[(String, String)],
    fold: &Fold,
    ask: &Picker,
) -> Drawn {
    draw_reusing(thread, (look, width), colors, roster, fold, ask, Drawn::default())
}

/// `draw` on top of PREVIOUS (the last frame's rows of THREAD): the earlier turns' rows stay
/// when nothing they depend on changed (`prefix`), only the current turn is drawn.
pub(crate) fn draw_reusing(
    thread: &Thread,
    (look, width): (Look, u16),
    colors: &Colors,
    roster: &[(String, String)],
    fold: &Fold,
    ask: &Picker,
    previous: Drawn,
) -> Drawn {
    // `@name` of an agent: in its color, in every message and note of this draw
    let mut marks: Vec<(String, Color)> = colors.iter().map(|(name, color)| (name.clone(), *color)).collect();

    marks.sort_by(|left, right| left.0.cmp(&right.0));
    markdown::set_marks(marks);

    let checkpoint = prefix::Checkpoint::of(thread, look, width, colors, roster, fold);
    let start = checkpoint.resume(previous);
    let resumed = start.is_some();

    let drawn = match look {
        Look::Lines => draw_lines(thread, width, colors, roster, fold, ask, (checkpoint, start)),
        Look::Bubbles => draw_bubbles(thread, width, colors, roster, fold, ask, (checkpoint, start)),
    };

    if resumed {
        memo::sweep_frame();
    } else {
        memo::sweep();
    }

    drawn
}

mod prefix;

#[cfg(test)]
#[path = "chat_prefix_tests.rs"]
mod prefix_tests;

mod memo;

#[cfg(test)]
#[path = "chat_tests.rs"]
mod tests;

/// Draw time of a thread on disk: `CODEHEAD_BENCH=<thread id> cargo test --release bench_draw -- --ignored --nocapture`.
#[cfg(test)]
#[path = "chat_bench_tests.rs"]
mod bench;

#[cfg(test)]
#[path = "chat_resume_tests.rs"]
mod resume_tests;

pub(crate) use crate::domain::chat::*;

mod events;

mod rows;
use rows::ask_rows;
use rows::run_thought_rows;
use rows::sub_rows;
use rows::thought_rows;

mod guard;
use guard::guard_rows;

mod metadata;
use metadata::ask_title;
use metadata::badge;
use metadata::color_of;
use metadata::edits_row;
use metadata::note_rows;
use metadata::thought_count;

mod kinds;
pub(crate) use kinds::Check;

mod progress;
pub(crate) use progress::Wave;
pub(crate) use progress::bar as progress_bar;

mod calls;
mod change_rows;
use calls::call_rows;
use calls::run_lines;
use calls::tool_label;
use calls::{run_secs, run_summary};

mod draw_lines;
use draw_lines::draw_lines;

mod bubbles;
use bubbles::KID;
use bubbles::box_style;
use bubbles::fill_bg;
use bubbles::head_row;
use bubbles::kid_rows;
use bubbles::kid_tag;
use bubbles::minute_divider;
use bubbles::name_row;
use bubbles::owner_bubble;

mod draw_bubbles;
use draw_bubbles::draw_bubbles;

mod attachments;
use attachments::clip_row;
use attachments::link_markers;
#[cfg(test)]
use attachments::widest;

mod shell;
use shell::shell_rows;

/// A box under construction: its 1st row, the style of its border.
#[derive(Clone)]
pub(super) struct Open {
    start: usize,
    border: Style,
    agent: Option<String>,
    /// The minute (local clock `HH:MM`) of the box's last item: an item of a later minute gets a
    /// divider with its time.
    minute: String,
    /// The label of its bottom border (the agent's name): 0 spans, a plain bottom border.
    name: Vec<Span<'static>>,
    /// The agent at work: the wave next to the name, in this color.
    wave: Option<Color>,
}
