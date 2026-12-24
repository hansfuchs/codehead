//! A changed text as its reader sees it: the paragraphs around each change rendered, before left, after right.

use ratatui::text::{Line, Span};

use super::body::Body;
use super::row::WIDE;
use crate::domain::changes::{FileDiff, Kind, Status};
use crate::ui::markdown::{Row, markdown};
use crate::ui::padding::{spaces, width};
use crate::ui::theme;

const MIDDLE: usize = 3;
/// Old blocks × new blocks that are compared; above: the hunks.
const MAX_CELLS: usize = 250_000;
const REST: usize = 10_000;
const ROWS: usize = 80;

/// 1 change of a text: the blocks before it, the blocks after it.
#[derive(Debug, Default, PartialEq)]
struct Edit {
    /// The heading both are under.
    under: String,
    old: Vec<String>,
    new: Vec<String>,
}

/// The rendered changes of FILE into BODY. False: too much to compare, draw its hunks.
pub(super) fn draw(body: &mut Body<'_, '_>, part: usize, file: &FileDiff) -> bool {
    let (old, new) = (
        blocks(&text_without(file, Kind::Add)),
        blocks(&text_without(file, Kind::Del)),
    );
    if old.len() * new.len() > MAX_CELLS {
        return false;
    }

    let prefix = body.prefix(2);
    let room = body.room();
    let whole = file.status == Status::New;

    let rows = super::super::memo::diff(file, body.site.width, &prefix, || {
        let pages: Vec<Vec<Row>> = edits(&old, &new)
            .iter()
            .map(|edit| edit_rows(edit, room, whole))
            .collect();

        pages
            .join(&Row::default())
            .into_iter()
            .map(|row| behind(&prefix, row))
            .collect()
    });

    super::edited::cut_part(body, REST + part, rows, ROWS);

    true
}

/// The text of 1 side of FILE, 1 blank line between its hunks: the lines not of kind BUT (the old side: all but the added ones).
fn text_without(file: &FileDiff, but: Kind) -> String {
    let of_hunk = |hunk: &crate::domain::changes::Hunk| {
        let lines = hunk.lines.iter().filter(|line| line.kind != but);

        lines.map(|line| line.text.as_str()).collect::<Vec<_>>().join("\n")
    };

    file.hunks.iter().map(of_hunk).collect::<Vec<_>>().join("\n\n")
}

/// The paragraphs of TEXT; a code block and a front matter stay whole.
fn blocks(text: &str) -> Vec<String> {
    let mut blocks: Vec<String> = Vec::new();
    let mut fenced = false;
    let mut open = false;

    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }

        if line.trim().is_empty() && !fenced {
            open = false;
            continue;
        }

        match blocks.last_mut().filter(|_| open) {
            Some(block) => {
                block.push('\n');
                block.push_str(line);
            }
            None => blocks.push(line.to_string()),
        }

        // a heading is a block of its own
        open = fenced || !line.starts_with('#');
    }

    blocks
}

/// The places where OLD and NEW differ.
fn edits(old: &[String], new: &[String]) -> Vec<Edit> {
    let common = common(old, new);
    let mut edits = Vec::new();
    let mut under = String::new();
    let (mut at_old, mut at_new) = (0, 0);

    for (next_old, next_new) in common.into_iter().chain([(old.len(), new.len())]) {
        if at_old < next_old || at_new < next_new {
            edits.push(Edit {
                under: under.clone(),
                old: old[at_old..next_old].to_vec(),
                new: new[at_new..next_new].to_vec(),
            });
        }

        // a renamed or new heading is what comes after it too, like a heading both sides have
        let passed = &new[at_new..new.len().min(next_new + 1)];

        if let Some(heading) = passed.iter().rfind(|block| block.starts_with('#')) {
            under.clone_from(heading);
        }

        (at_old, at_new) = (next_old + 1, next_new + 1);
    }

    edits
}

/// The pairs of blocks both sides have, in order.
fn common(old: &[String], new: &[String]) -> Vec<(usize, usize)> {
    let mut table = vec![vec![0u32; new.len() + 1]; old.len() + 1];

    for (i, before) in old.iter().enumerate().rev() {
        for (j, after) in new.iter().enumerate().rev() {
            let either = table[i + 1][j].max(table[i][j + 1]);

            table[i][j] = u32::from(before == after) * (table[i + 1][j + 1] + 1);
            table[i][j] = table[i][j].max(either);
        }
    }

    let mut pairs = Vec::new();
    let (mut i, mut j) = (0, 0);

    while i < old.len() && j < new.len() {
        if old[i] == new[j] {
            pairs.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if table[i + 1][j] >= table[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }

    pairs
}

fn note(text: &str) -> Row {
    Row::plain(Line::from(Span::styled(text.to_string(), theme::muted())))
}

/// EDIT in ROOM columns; WHOLE: the file is new, 0 word about it.
fn edit_rows(edit: &Edit, room: usize, whole: bool) -> Vec<Row> {
    let page = |blocks: &[String]| {
        let own = blocks.first().is_some_and(|block| block.starts_with('#'));
        let heading = Some(&edit.under).filter(|under| !own && !under.is_empty());
        let parts: Vec<&str> = heading.into_iter().chain(blocks).map(String::as_str).collect();

        parts.join("\n\n")
    };

    if edit.old.is_empty() || edit.new.is_empty() {
        let (word, blocks) = if edit.old.is_empty() {
            ("new", &edit.new)
        } else {
            ("removed", &edit.old)
        };

        let mut rows = if whole { Vec::new() } else { vec![note(word)] };

        rows.extend(markdown(&page(blocks), room, &[]));

        return rows;
    }

    if room + 4 < WIDE {
        let mut rows = vec![note("before")];

        rows.extend(markdown(&page(&edit.old), room, &[]));
        rows.push(Row::default());
        rows.push(note("after"));
        rows.extend(markdown(&page(&edit.new), room, &[]));

        return rows;
    }

    let half = (room - MIDDLE) / 2;

    let page_of = |word: &str, blocks: &[String]| {
        let mut rows = vec![note(word)];

        rows.extend(markdown(&page(blocks), half, &[]));
        rows
    };

    side_by_side(page_of("before", &edit.old), page_of("after", &edit.new), half + MIDDLE)
}

/// LEFT, and RIGHT from column AT on.
fn side_by_side(left: Vec<Row>, right: Vec<Row>, at: usize) -> Vec<Row> {
    let count = left.len().max(right.len());
    let mut right = right.into_iter();
    let mut left = left.into_iter();
    let mut rows = Vec::with_capacity(count);

    for _ in 0..count {
        let mut row = left.next().unwrap_or_default();
        let gap = at.saturating_sub(width(&row.line));

        row.line.spans.push(Span::raw(spaces(gap)));
        row.wrap = 0;

        if let Some(other) = right.next() {
            join(&mut row, other, at);
        }

        rows.push(row);
    }

    rows
}

fn join(row: &mut Row, other: Row, at: usize) {
    let offset = u16::try_from(at).unwrap_or(u16::MAX);
    let moved = |(from, to, text): (u16, u16, String)| (from + offset, to + offset, text);

    row.line.spans.extend(other.line.spans);
    row.links.extend(other.links.into_iter().map(moved));
    row.copies.extend(other.copies.into_iter().map(moved));
}

fn behind(prefix: &[Span<'static>], row: Row) -> Row {
    let at = prefix.iter().map(Span::width).sum();
    let mut out = Row::plain(Line::from(prefix.to_vec()));

    join(&mut out, row, at);

    out
}

#[cfg(test)]
#[path = "chat_sections_prose_tests.rs"]
mod tests;
