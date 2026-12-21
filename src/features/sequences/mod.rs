//! The sequences tab of the start screen: 2 sub-tabs, every edit saved at once (0 save buttons).
//! - sequences: the sequences left (built-in, user, repo), the rail of the picked sequence right. On the
//!   rail: a add a step (fuzzy picker: a shared step, a new shared step, a one-off), enter edit,
//!   J K move, d remove, g gate, o gate outcome, L loop, + - loop max, s save a one-off as
//!   a shared step. A shared step edited from a sequence changes every sequence that uses it (the editor
//!   says which); f forks it into a one-off of this sequence.
//! - steps: the step library: usage count, n new, enter edit, R rename (sequences follow), D
//!   duplicate, d d delete (each sequence keeps the text as a one-off), ctrl+d ctrl+d resets an edited built-in, r reads the files again.
//!
//! ←→ on a list: the other sub-tab. ctrl+f searches the list.

pub(crate) mod sequence_rail;

pub(crate) mod sequence_bar;

use std::path::PathBuf;

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};
use unicode_width::UnicodeWidthStr;

use crate::engine::sequences::{self, Gate, Layer, Library, Loop, Node, Sequence, Step};
use crate::ui::textarea::{Outcome, TextArea};
use crate::ui::theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sub {
    Sequences,
    Steps,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    List,
    Rail,
    Editor,
}

/// What the tab asks the app for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Out {
    None,
    Toast(String),
    /// ↑ on the top row: the tab bar takes the keys.
    Up,
}

/// A 1-line input for a name, a loop's condition, a gate outcome.
#[derive(Clone, Debug, PartialEq)]
enum Ask {
    NewSequence,
    DuplicateSequence,
    RenameSequence,
    NewStep,
    DuplicateStep,
    RenameStep,
    /// Save node I (a one-off) as a shared step.
    Promote(usize),
    /// The loop of node FROM back to TO: its condition.
    LoopUntil(usize, usize),
    /// A gate outcome of node FROM to TO: its label.
    Outcome(usize, usize),
}

/// Picking a node on the rail for a loop / gate outcome of node FROM.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Loop(usize),
    Outcome(usize),
}

/// What the editor edits.
#[derive(Clone, Debug, PartialEq)]
enum Edit {
    Step(String),
    /// Node I of the open sequence; SHARED: the step it uses.
    Node(usize, Option<String>),
}

struct Editor {
    what: Edit,
    /// (label, input, shared: an edit reaches every sequence of the step).
    fields: Vec<(&'static str, TextArea, bool)>,
    field: usize,
    gate: bool,
    /// The gate when the editor opened (a toggle counts as an edit).
    gate0: bool,
}

/// A row of the add-step picker.
#[derive(Clone, Debug, PartialEq)]
enum PickRow {
    /// A check, if, gate or action step with defaults that run as they are.
    Kind(sequences::Kind),
    OneOff(String),
    NewStep(String),
    Step(String),
}

pub(crate) struct SequencesTab {
    sub: Sub,
    lib: Library,
    dir: Option<PathBuf>,
    at: usize,
    filter: String,
    filtering: bool,
    focus: Focus,
    /// The sequence on the rail (a copy; every change saved).
    sequence: Option<Sequence>,
    node: usize,
    rail_off: usize,
    editor: Option<Editor>,
    picker: Option<(TextArea, usize)>,
    ask: Option<(Ask, TextArea)>,
    target: Option<Target>,
    armed: bool,
    /// A 1st ctrl+d: a 2nd resets the edited built-in.
    reset_armed: bool,
    /// The last esc in the editor: a 2nd within 2 s drops its edits.
    esc_at: Option<std::time::Instant>,
    error: Option<String>,
    note: Option<String>,
    shortcuts: crate::ui::shortcuts::Pick,
    hit_regions: HitRegionsState,
}

fn input(single: bool, placeholder: &str, text: &str) -> TextArea {
    let mut area = TextArea::new(single, placeholder);

    area.style = Some(theme::panel());
    area.set_text(text);
    area.move_end();
    area
}

impl SequencesTab {
    pub(crate) fn new(dir: Option<PathBuf>) -> SequencesTab {
        let mut tab = Self {
            sub: Sub::Sequences,
            lib: Library::default(),
            dir,
            at: 0,
            filter: String::new(),
            filtering: false,
            focus: Focus::List,
            sequence: None,
            node: 0,
            rail_off: 0,
            editor: None,
            picker: None,
            ask: None,
            target: None,
            armed: false,
            reset_armed: false,
            esc_at: None,
            error: None,
            note: None,
            shortcuts: crate::ui::shortcuts::Pick::default(),
            hit_regions: HitRegionsState {
                list_rect: Rect::default(),
                rows: Vec::new(),
                rail_rows: Vec::new(),
                sub_rects: Vec::new(),
                filter: Rect::default(),
                field_rects: Vec::new(),
            },
        };

        tab.reload();
        tab
    }

    /// The tab shows: the files read again.
    pub(crate) fn enter(&mut self) {
        self.reload();
    }

    /// Open sequence SLUG on the rail.
    pub(crate) fn open(&mut self, slug: &str) {
        self.sub = Sub::Sequences;
        self.filter.clear();
        self.reload();

        if let Some(i) = self.lib.sequences.iter().position(|sequence| sequence.slug == slug) {
            self.at = i;
            self.load_sequence();
            self.focus = Focus::Rail;
        }
    }

    /// Keys go to an input (the app keeps its letter keys away).
    pub(crate) fn typing(&self) -> bool {
        self.filtering
            || self.ask.is_some()
            || self.picker.is_some()
            || self.editor.is_some()
            || self.target.is_some()
            || self.focus != Focus::List
    }

    fn reload(&mut self) {
        self.lib = Library::load(self.dir.as_deref());
        let count = self.list().len();

        self.at = self.at.min(count.saturating_sub(1));

        if self.sub == Sub::Sequences {
            reload_keep(self);
        }
    }

    /// Indexes of the list rows (sequences or steps), the filter applied.
    fn list(&self) -> Vec<usize> {
        let query = self.filter.to_lowercase();

        match self.sub {
            Sub::Sequences => (0..self.lib.sequences.len())
                .filter(|&i| {
                    query.is_empty()
                        || self.lib.sequences[i].name.to_lowercase().contains(&query)
                        || self.lib.sequences[i].slug.contains(&query)
                })
                .collect(),
            Sub::Steps => (0..self.lib.steps.len())
                .filter(|&i| {
                    query.is_empty()
                        || self.lib.steps[i].name.contains(&query)
                        || self.lib.steps[i].description.to_lowercase().contains(&query)
                })
                .collect(),
        }
    }

    fn cur_step(&self) -> Option<&Step> {
        (self.sub == Sub::Steps)
            .then(|| self.list().get(self.at).and_then(|&i| self.lib.steps.get(i)))
            .flatten()
    }

    // ---------- keys ----------

    // ---------- editors ----------

    // ---------- draw ----------
}

/// The rail rows of NODES: ✓ a library step, ○ a one-off, the kind marks of the steps codehead
/// runs or decides (`sequence_bar::kind_mark`), the tags. The sequences tab and the new thread's
/// sequence dropdown draw them.
pub(crate) fn rail_rows(nodes: &[sequences::Resolved]) -> Vec<sequence_rail::Row> {
    nodes
        .iter()
        .map(|node| {
            let shared = if node.step.is_some() {
                ("✓", Style::default().fg(theme::pal().success()))
            } else {
                ("○", theme::muted())
            };

            let (mark, mark_style) = sequence_bar::kind_mark(node, shared);

            let mut row = sequence_bar::rail_row(node, mark, mark_style);

            if node.step.is_none() && node.kind == sequences::Kind::Agent {
                row.tags.insert(0, ("one-off".to_string(), theme::muted()));
            }

            row
        })
        .collect()
}

/// The head of SEQUENCE (its NODES): name · n steps · layer · its budget (`90 min`).
pub(crate) fn head_line(sequence: &sequences::Sequence, nodes: &[sequences::Resolved]) -> Line<'static> {
    let layer = match (sequence.layer, sequence.edited) {
        (_, true) => "edited built-in".to_string(),
        (layer, _) => layer.label().to_string(),
    };

    Line::from(vec![
        Span::styled(sequence.name.clone(), theme::bold()),
        Span::styled(
            format!(
                " · {} · {layer}{}",
                crate::domain::naming::counted(nodes.len(), "step"),
                budget_label(sequence)
            ),
            theme::muted(),
        ),
    ])
}

/// ` · 90 min`: the sequence's budget, so the owner sees it before it trips; empty: no limit.
pub(crate) fn budget_label(sequence: &sequences::Sequence) -> String {
    sequence
        .budget_minutes
        .filter(|minutes| *minutes > 0)
        .map_or_default(|minutes| format!(" · {minutes} min"))
}

fn list_names(names: &[String]) -> String {
    if names.len() <= 3 {
        names.join(", ")
    } else {
        format!("{}, +{}", names[..3].join(", "), names.len() - 3)
    }
}

#[cfg(test)]
#[path = "sequences_builder_tests.rs"]
mod builder_tests;
#[cfg(test)]
#[path = "sequences_frames_tests.rs"]
mod frames_tests;
#[cfg(test)]
#[path = "sequences_tests.rs"]
mod tests;

mod canvas;
mod draw;
mod draw_helpers;
mod key;
mod key_helpers;
mod kind_fields;
mod mouse;
mod rail_arcs;
mod rail_edits;
mod updates;

mod storage;

mod edits;

mod picker;

mod editor;

mod help;

struct HitRegionsState {
    list_rect: Rect,
    rows: Vec<(Rect, usize)>,
    rail_rows: Vec<(Rect, usize)>,
    sub_rects: Vec<(Rect, Sub)>,
    filter: Rect,
    field_rects: Vec<(Rect, usize)>,
}

fn reload_keep(tab: &mut SequencesTab) {
    let keep = tab.sequence.as_ref().map(|sequence| sequence.slug.clone());

    match keep.and_then(|slug| tab.lib.sequences.iter().find(|sequence| sequence.slug == slug).cloned()) {
        Some(sequence) if tab.focus != Focus::List => tab.sequence = Some(sequence),
        _ => tab.load_sequence(),
    }
}
