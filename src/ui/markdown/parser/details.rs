//! `<details>` / `<summary>`: a fold. Closed: its summary row only. Open: its text 2 columns in.

use super::html::html_break;
use super::{
    Block, HtmlPart, Line, MarkdownState, Modifier, Piece, Row, Span, Style, UnicodeWidthStr, margin, theme, wrap,
};

const CLOSED: &str = "▶ ";
const OPEN: &str = "▼ ";
/// The summary of a fold without one (as GitHub).
const NO_SUMMARY: &str = "Details";

/// The folds of a text: which are open, where the render is in them.
pub(super) struct Folds<'source> {
    /// The folds the reader flipped. None: 0 folds, `<details>` is a line break (every view
    /// but a PR's).
    toggled: Option<&'source [usize]>,
    /// The folds read so far: the index of the next one.
    seen: usize,
    /// The folds around the render, the outer one first: open?
    around: Vec<bool>,
    /// A fold whose summary row is not drawn yet: its index.
    pending: Option<usize>,
    /// The fold whose summary the render is in.
    summary: Option<usize>,
    /// The rows so far when an open fold's summary was drawn: its text starts there, 0 gap.
    text_at: Option<usize>,
}

impl<'source> Folds<'source> {
    pub(super) fn new(toggled: Option<&'source [usize]>) -> Folds<'source> {
        Folds {
            toggled,
            seen: 0,
            around: Vec::new(),
            pending: None,
            summary: None,
            text_at: None,
        }
    }

    /// ROWS so far end with the summary of an open fold: its text comes next.
    pub(super) fn text_starts(&self, rows: usize) -> bool {
        self.text_at == Some(rows)
    }

    /// The render is in a closed fold, below its summary: 0 rows.
    pub(super) fn hidden(&self) -> bool {
        self.summary.is_none() && self.around.contains(&false)
    }

    /// The text is a PR's: folds, prose in a fence wraps at words.
    pub(super) fn active(&self) -> bool {
        self.toggled.is_some()
    }

    fn open(&self, index: usize, attribute: bool) -> bool {
        self.toggled.is_none_or(|toggled| attribute != toggled.contains(&index))
    }
}

/// PART read as a part of a fold: its tags, the text a closed fold hides. False: 0 fold part,
/// the HTML render draws it.
pub(super) fn fold_tag(state: &mut MarkdownState<'_>, part: &HtmlPart<'_>) -> bool {
    if state.table.is_some() || !state.folds.active() {
        return false;
    }

    match part {
        HtmlPart::Tag(name, false, raw) if name == "details" => start_fold(state, raw),
        HtmlPart::Tag(name, true, _) if name == "details" => end_fold(state),
        HtmlPart::Tag(name, false, _) if name == "summary" && state.folds.pending.is_some() => start_summary(state),
        HtmlPart::Tag(name, true, _) if name == "summary" && state.folds.summary.is_some() => end_summary(state),
        HtmlPart::Text(text) if text.trim().is_empty() && state.folds.pending.is_some() => {}
        _ => {
            default_summary(state);
            return state.folds.hidden();
        }
    }

    true
}

fn start_fold(state: &mut MarkdownState<'_>, raw: &str) {
    default_summary(state);
    let index = state.folds.seen;

    state.folds.seen += 1;

    if state.folds.hidden() {
        state.folds.around.push(false);
        return;
    }

    let attribute = raw
        .trim_end_matches(['>', '/'])
        .split_whitespace()
        .skip(1)
        .any(|word| word.eq_ignore_ascii_case("open") || word.to_ascii_lowercase().starts_with("open="));
    let style = *state.styles.last().unwrap_or(&Style::default());

    html_break(state, style);

    // 0 gap between 2 summaries: a list of folds
    if state.out.last().is_some_and(|row| row.fold.is_none()) {
        blank_row(state);
    }

    state.folds.around.push(state.folds.open(index, attribute));
    state.folds.pending = Some(index);
}

fn start_summary(state: &mut MarkdownState<'_>) {
    let Some(index) = state.folds.pending.take() else {
        return;
    };

    let style = *state.styles.last().unwrap_or(&Style::default());

    state.folds.summary = Some(index);
    state.block = Some(fresh_block(state));
    state.styles.push(style.add_modifier(Modifier::BOLD));
}

fn end_summary(state: &mut MarkdownState<'_>) {
    let Some(index) = state.folds.summary.take() else {
        return;
    };

    let pieces = state.block.take().map_or_default(|block| block.pieces);

    state.styles.pop();
    summary_rows(state, index, pieces);
}

/// The summary row of a fold that has 0 `<summary>` (its text starts, or it ends).
pub(super) fn default_summary(state: &mut MarkdownState<'_>) {
    if let Some(index) = state.folds.pending.take() {
        summary_rows(state, index, Vec::new());
    }
}

fn summary_rows(state: &mut MarkdownState<'_>, index: usize, mut pieces: Vec<Piece>) {
    let open = state.folds.around.last().copied().unwrap_or(true);
    let bold = state
        .styles
        .last()
        .copied()
        .unwrap_or_default()
        .add_modifier(Modifier::BOLD);

    while pieces.last().is_some_and(|piece| piece.text.trim().is_empty()) {
        pieces.pop();
    }

    if pieces.is_empty() {
        pieces.push(Piece {
            text: NO_SUMMARY.into(),
            style: bold,
            ..Default::default()
        });
    }

    let edge = margin(&state.prefix, state.quote, state.lists.len());
    let mark = Span::styled(if open { OPEN } else { CLOSED }, theme::muted());
    let first = [edge.clone(), vec![mark]].concat();
    let rest = [edge, vec![Span::raw(" ".repeat(OPEN.width()))]].concat();
    let rows = wrap(&pieces, state.width, &first, &rest);

    state.out.extend(rows.into_iter().map(|row| Row {
        fold: Some(index),
        ..row
    }));

    if open {
        state.prefix.push(Span::raw(" ".repeat(OPEN.width())));
        state.folds.text_at = Some(state.out.len());
    }

    state.block = Some(fresh_block(state));
}

fn end_fold(state: &mut MarkdownState<'_>) {
    default_summary(state);

    // a summary that never ends: the fold's end ends it
    end_summary(state);

    let style = *state.styles.last().unwrap_or(&Style::default());

    match state.folds.around.pop() {
        Some(true) if !state.folds.hidden() => {
            html_break(state, style);
            state.prefix.pop();
            blank_row(state);
            state.block = Some(fresh_block(state));
        }
        _ => {}
    }
}

fn fresh_block(state: &MarkdownState<'_>) -> Block {
    let edge = margin(&state.prefix, state.quote, state.lists.len());

    Block {
        pieces: Vec::new(),
        first: edge.clone(),
        rest: edge,
    }
}

/// The HTML at AT starts a fold right below the summary of the fold before it: a list of folds,
/// 0 gap between them.
pub(super) fn joins_fold(state: &MarkdownState<'_>, at: usize) -> bool {
    let next = state.markdown.get(at..).unwrap_or_default().trim_start();
    let tag = "<details";

    state.folds.active()
        && state.out.last().is_some_and(|row| row.fold.is_some())
        && next
            .get(..tag.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(tag))
}

/// An empty row between a fold and the text around it.
fn blank_row(state: &mut MarkdownState<'_>) {
    if state.out.last().is_some_and(|row| !is_blank(row)) && !state.folds.text_starts(state.out.len()) {
        state.out.push(Row::plain(Line::from(state.prefix.clone())));
    }
}

/// The rows of a PR's text end with an empty row (a fold's end left it, 2 columns in or not).
pub(super) fn ends_blank(state: &MarkdownState<'_>) -> bool {
    state.folds.active() && state.out.last().is_some_and(is_blank)
}

fn is_blank(row: &Row) -> bool {
    row.line.spans.iter().all(|span| span.content.trim().is_empty())
}

/// The empty rows a fold's end left at the end of the text: out.
pub(super) fn trim_end(state: &mut MarkdownState<'_>) {
    if state.folds.seen == 0 {
        return;
    }

    while state.out.last().is_some_and(is_blank) {
        state.out.pop();
    }
}
