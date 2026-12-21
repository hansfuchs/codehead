//! A sequence row of the thread view (above the subagents row), 1 per agent with a sequence: the
//! agent's sequence, its current step, a wait (gate, loop max), a pending / queued switch, warnings.
//! A click (or the agents box: sequence) opens its box:
//! - steps: the rail (marks, arcs), enter: the step's text; s skip, j jump, c change the sequence,
//!   e edit it in the sequences screen, d d removes it.
//! - change sequence: the sequences (typed text filters) → `switch now` / `after current sequence` / cancel
//!   (asked at once in the same box: 0 frame where the chat waits on a hidden choice) → the start
//!   step. `now`: the host stops the running turn at its next tool boundary.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap};
use serde_json::{Value, json};

use crate::engine::sequences::run::{SequenceState, Wait};
use crate::engine::sequences::{self, Kind, Library, Resolved};
use crate::features::sequences::sequence_rail;
use crate::ui::theme;

/// What a key asks the view to do.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Act {
    None,
    /// A host command (op, command).
    Host(&'static str, Value),
    /// Answer the wait with CHOICE: the prompt's text goes along as the note.
    Answer(String),
    /// Open the sequences screen on sequence SLUG.
    Edit(String),
}

#[derive(Clone, Debug, PartialEq)]
enum Mode {
    Steps,
    /// The sequences to switch to; typed filter.
    Pick(String),
    /// A sequence runs: now, after, cancel.
    How(String),
    /// The start step of the new sequence (MODE `now` / `set`).
    Start(String),
}

pub(crate) struct SequenceBar {
    /// The agent the sequence belongs to.
    pub agent: String,
    /// enter on a step: its text below the rail.
    detail: bool,
    pub state: Option<SequenceState>,
    nodes: Vec<Resolved>,
    name: String,
    dir: PathBuf,
    lib: Library,
    warnings: Vec<(usize, String)>,
    /// Guests of the nodes that are not active roster agents: their steps run on `agent`.
    absent: Vec<String>,
    updated: u64,
    read_at: Option<Instant>,
    lib_at: Option<Instant>,
    popup_state: PopupState,
}

impl Default for SequenceBar {
    fn default() -> Self {
        Self {
            agent: String::new(),
            detail: false,
            state: None,
            nodes: Vec::new(),
            name: String::new(),
            dir: PathBuf::new(),
            lib: Library::default(),
            warnings: Vec::new(),
            absent: Vec::new(),
            updated: 0,
            read_at: None,
            lib_at: None,
            popup_state: PopupState {
                open: false,
                del_armed: false,
                mode: Mode::Steps,
                cur: 0,
                offset: 0,
                bar: Rect::default(),
                popup: Rect::default(),
                rows: Vec::new(),
                hover: false,
            },
        }
    }
}

impl SequenceBar {
    /// The sequence row of AGENT.
    pub(crate) fn new(agent: &str) -> SequenceBar {
        SequenceBar {
            agent: agent.to_string(),
            ..Default::default()
        }
    }

    /// The sequence waits at a gate.
    pub(crate) fn waits_gate(&self) -> bool {
        self.state.as_ref().is_some_and(|run| run.wait == Some(Wait::Gate))
    }

    /// The step a gate's outcome CHOICE goes back to. None: 0 such outcome (approve, a loop's
    /// choice).
    pub(crate) fn outcome_target(&self, choice: &str) -> Option<String> {
        let run = self.state.as_ref()?;
        let (_, target) = self.nodes.get(run.node)?.edges.iter().find(|(key, _)| key == choice)?;

        self.nodes.get(*target).map(|node| node.title.clone())
    }

    /// The sequence's wait as an ask for the question picker under the stream: a gate (approve or an
    /// outcome), a loop at its max (1 more round, move on). Its choices: `_options` (id, name); the prompt's text goes along as the note.
    /// None: 0 wait.
    pub(crate) fn wait_ask(&self) -> Option<crate::domain::chat::Ask> {
        wait_ask_sequence_bar(self)
    }

    /// The answer OPTION (an id of `wait_ask`): the sequence's step to send, the wait gone here.
    pub(crate) fn wait_answer(&mut self, option: &str) -> Option<Act> {
        let run = self.state.as_mut()?;

        run.wait.as_ref()?;
        run.wait = None;
        Some(Act::Answer(option.to_string()))
    }

    /// The agent's sequence of thread T (read by the caller: 1 read for every row). FORCE: also when
    /// T is not newer. True: the sequence changed.
    pub(crate) fn sync(&mut self, thread: &crate::engine::store::Thread, force: bool) -> bool {
        if thread.updated == self.updated && !force {
            return false;
        }

        self.updated = thread.updated;
        let sequence = thread.sequence_of(&self.agent);
        let changed = self.state != sequence;

        self.state = sequence;
        self.dir = thread.work_dir();
        reload_lib(force, self);

        changed
    }

    pub(crate) fn close(&mut self) {
        self.popup_state.open = false;
    }

    pub(crate) fn is_open(&self) -> bool {
        self.popup_state.open
    }

    /// Open on the steps (the current one under the cursor), or on the wait's choices.
    pub(crate) fn open(&mut self) {
        self.popup_state.open = true;
        self.detail = false;
        self.lib_at = None;
        let dir = self.dir.clone();

        self.lib = Library::load(Some(&dir));
        reload_lib(false, self);

        match &self.state {
            None => self.pick(),
            // the steps (a wait: the question picker under the stream answers it; a: here)
            Some(run) => {
                self.popup_state.cur = run.node;
                self.popup_state.mode = Mode::Steps;
            }
        }
    }

    /// Open on the sequences to switch to (`> sequence`).
    pub(crate) fn pick(&mut self) {
        self.popup_state.open = true;
        self.popup_state.mode = Mode::Pick(String::new());

        self.popup_state.cur = self
            .state
            .as_ref()
            .and_then(|run| {
                self.lib
                    .sequences
                    .iter()
                    .position(|sequence| sequence.slug == run.sequence)
            })
            .unwrap_or(0);

        self.popup_state.offset = 0;
    }

    fn picks(&self, filter: &str) -> Vec<usize> {
        let query = filter.to_lowercase();

        (0..self.lib.sequences.len())
            .filter(|&i| {
                query.is_empty()
                    || self.lib.sequences[i].name.to_lowercase().contains(&query)
                    || self.lib.sequences[i].slug.contains(&query)
            })
            .collect()
    }

    fn running(&self) -> bool {
        self.state.as_ref().is_some_and(|run| !run.finished)
    }

    fn len(&self) -> usize {
        match &self.popup_state.mode {
            Mode::Steps => self.nodes.len(),
            Mode::Pick(query) => self.picks(query).len(),
            Mode::How(_) => 3,
            Mode::Start(slug) => self.lib.sequence(slug).map_or(0, |sequence| sequence.steps.len()),
        }
    }

    /// Rows for the sequence area: 0 (closed: the agent card shows the step) or the row + the open
    /// box (0 sequence: the row says so).
    pub(crate) fn rows(&self, width: u16, max: u16) -> u16 {
        if !self.popup_state.open {
            return 0;
        }

        let warnings = self.warning_rows(usize::from(width.saturating_sub(4))).len() as u16;
        let body = self.len().max(1) as u16 + 4 + if self.detail { 8 } else { 0 } + warnings;

        (1 + body).min(max.max(1))
    }

    /// The warnings as rows of max. WIDTH columns: max. 4 rows, a cut one ends in `…`.
    fn warning_rows(&self, width: usize) -> Vec<String> {
        let text = self
            .warnings
            .iter()
            .map(|(node, warning)| format!("! {}: {warning}", node + 1))
            .collect::<Vec<_>>()
            .join("\n");

        crate::ui::text_wrap::rows_max(&text, width, 4)
    }

    fn frame_text(&self) -> (String, &'static str) {
        match &self.popup_state.mode {
            Mode::Steps if self.state.as_ref().is_some_and(|run| run.wait.is_some()) => (
                format!("sequence · {} · @{}", self.name, self.agent),
                "the wait: answer below the stream · ↑↓: move · enter: text · s: skip · j: jump · c: change · e: edit · esc: close",
            ),
            Mode::Steps
                if self
                    .state
                    .as_ref()
                    .is_some_and(|run| run.pending.is_some() || run.queued.is_some()) =>
            {
                (
                    format!("sequence · {} · @{}", self.name, self.agent),
                    "↑↓: move · enter: text · u: undo switch · s: skip · j: jump · c: change · e: edit · esc: close",
                )
            }
            Mode::Steps => (
                format!("sequence · {} · @{}", self.name, self.agent),
                "↑↓: move · enter: text · s: skip · j: jump here · c: change · e: edit · d d: remove · esc: close",
            ),
            Mode::Pick(_) => (
                format!("pick a sequence for @{}", self.agent),
                "type: search · ↑↓: move · enter: pick · esc: close",
            ),
            Mode::How(_) => (
                format!("change the sequence of @{}", self.agent),
                "↑↓: move · enter: pick · esc: back",
            ),
            Mode::Start(_) => ("start step".into(), "↑↓: move · enter: switch · esc: back"),
        }
    }

    fn list(&mut self, frame: &mut Frame, area: Rect, rows: &[(String, String)], focus: bool) {
        self.popup_state.offset = crate::ui::dropdown::fit(
            self.popup_state.offset,
            self.popup_state.cur,
            rows.len(),
            usize::from(area.height),
        );

        for (row, (label, detail)) in rows
            .iter()
            .enumerate()
            .skip(self.popup_state.offset)
            .take(usize::from(area.height))
        {
            draw_list_row(frame, area, focus, row, label, detail, self);
        }
    }
}

/// A rail row of node N: MARK, its title, its tags (gate, verdict). The builder adds `one-off`:
/// where a step's text lives matters there, not in the thread's sequence box.
pub(crate) fn rail_row(node: &Resolved, mark: &str, mark_style: Style) -> sequence_rail::Row {
    let mut tags = Vec::new();

    if node.gate && node.kind != Kind::Gate {
        tags.push(("⏸".to_string(), theme::fg(theme::pal().attention())));
    }

    if node.verdict {
        tags.push(("verdict".to_string(), theme::muted()));
    }

    if node.kind == Kind::Gate && !node.skip.is_empty() {
        tags.push((format!("skips when {}", node.skip), theme::muted()));
    }

    // a guest step: in its agent's color, so a second opinion stands out in the rail
    if !node.agent.is_empty() {
        tags.push((
            format!("@{}", node.agent),
            theme::fg(crate::domain::agents::color(Some(&node.agent))),
        ));
    }

    sequence_rail::Row {
        mark: (mark.to_string(), mark_style),
        title: node.title.clone(),
        title_style: Style::default(),
        tags,
    }
}

/// The mark of a step that has not run: `$` codehead runs it, `◇` codehead decides, `■` the owner
/// decides, `↑` an action, else DEFAULT.
pub(crate) fn kind_mark<'mark>(node: &Resolved, default: (&'mark str, Style)) -> (&'mark str, Style) {
    match node.kind {
        Kind::Check => ("$", theme::muted()),
        Kind::If => ("◇", theme::muted()),
        Kind::Gate => ("■", theme::muted()),
        Kind::Action => ("↑", theme::muted()),
        Kind::Agent => default,
    }
}

fn dur(ms: u64) -> String {
    let secs = ms / 1000;

    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else {
        format!("{}h{:02}", secs / 3600, secs / 60 % 60)
    }
}

#[cfg(test)]
#[path = "sequences_bar_wait_tests.rs"]
mod wait_tests;

pub(crate) use crate::engine::sequences::run::WAIT_TOOL;

mod draw_helpers;
mod key;
mod mouse;
mod render;
mod tick;
mod wait;
use wait::wait_ask_sequence_bar;

fn reload_lib(force: bool, bar: &mut SequenceBar) {
    if force
        || bar
            .lib_at
            .is_none_or(|loaded| loaded.elapsed() > Duration::from_secs(5))
    {
        bar.lib = Library::load(Some(&bar.dir));
        bar.lib_at = Some(Instant::now());
    }

    bar.nodes.clear();
    bar.warnings.clear();
    bar.absent.clear();
    bar.name.clear();

    if let Some(run) = &bar.state {
        bar.name = run.title.clone();

        if let Some(sequence) = bar.lib.sequence(&run.sequence) {
            bar.name = sequence.name.clone();
            bar.nodes = sequences::resolve(sequence, &bar.lib);
            let roster = crate::engine::roster::active();

            bar.warnings = sequences::warnings(&bar.nodes, &bar.agent, &roster, &bar.dir);
            bar.absent = bar
                .nodes
                .iter()
                .filter(|node| !node.agent.is_empty() && !roster.iter().any(|guest| guest.name == node.agent))
                .map(|node| node.agent.clone())
                .collect();
        }
    }
}

fn draw_list_row(
    frame: &mut Frame<'_>,
    area: Rect,
    focus: bool,
    row: usize,
    label: &str,
    detail: &str,
    bar: &mut SequenceBar,
) {
    let row_area = Rect {
        y: area.y + (row - bar.popup_state.offset) as u16,
        height: 1,
        ..area
    };
    let on = row == bar.popup_state.cur;

    let style = if on {
        if focus {
            theme::pill().add_modifier(Modifier::BOLD)
        } else {
            theme::panel().add_modifier(Modifier::BOLD)
        }
    } else {
        theme::text()
    };

    let label_width = 28.min(usize::from(row_area.width) / 2);
    let line = Line::from(vec![
        Span::styled(
            format!(" {:<label_width$} ", crate::ui::thread_card::fit(label, label_width)),
            style,
        ),
        Span::styled(
            crate::ui::thread_card::fit(detail, usize::from(row_area.width).saturating_sub(label_width + 3)),
            if on { style } else { theme::muted() },
        ),
    ]);

    frame.render_widget(
        Paragraph::new(line).style(if on { style } else { Style::default() }),
        row_area,
    );
    bar.popup_state.rows.push((row_area, row));
}

mod text;

struct PopupState {
    open: bool,
    /// `d d`: the 1st `d` armed the sequence's removal.
    del_armed: bool,
    mode: Mode,
    cur: usize,
    offset: usize,
    bar: Rect,
    popup: Rect,
    rows: Vec<(Rect, usize)>,
    hover: bool,
}
