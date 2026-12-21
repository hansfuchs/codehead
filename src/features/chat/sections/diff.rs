//! The hunks of a changed file: old and new side by side where the lines fit in their half, else
//! 1 column. Blocks with only added or only removed lines take the whole width.

use ratatui::style::Style;
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthChar;

use super::body::place_url;
use super::row::WIDE;
use crate::domain::changes::{FileDiff, Hunk, Kind};
use crate::ui::diff_paint::{Painted, change_run, paint, painted_spans, tints};
use crate::ui::markdown::Row;
use crate::ui::padding::spaces;
use crate::ui::theme;

/// Columns of a line number and the space after it.
const NUMBER: usize = 5;
/// Columns of a sign and the space after it.
const SIGN: usize = 2;
/// Columns between the halves.
const MIDDLE: usize = 3;
/// 1 line in this many may wrap in its half.
const WRAPS: usize = 5;

/// 1 line of a hunk, its shared indent cut.
struct Cell {
    number: Option<u32>,
    kind: Kind,
    painted: Painted,
}

/// Where the rows of a file go.
pub(super) struct Sheet<'sheet> {
    pub prefix: &'sheet [Span<'static>],
    /// Columns behind the prefix.
    pub room: usize,
    pub path: &'sheet str,
}

impl Sheet<'_> {
    fn row(&self, spans: Vec<Span<'static>>, line: Option<u32>) -> Row {
        let start: usize = self.prefix.iter().map(Span::width).sum();
        let column = |at: usize| u16::try_from(at).unwrap_or(u16::MAX);

        let links = line.map(|line| {
            (
                column(start),
                column(start + NUMBER - 1),
                place_url(self.path, line as usize),
            )
        });

        Row {
            links: links.into_iter().collect(),
            ..Row::plain(Line::from([self.prefix.to_vec(), spans].concat()))
        }
    }
}

/// The hunks of FILE, 1 blank row between 2.
pub(super) fn rows(sheet: &Sheet<'_>, file: &FileDiff) -> Vec<Row> {
    let mut rows = Vec::new();

    for (i, hunk) in file.hunks.iter().enumerate() {
        if i > 0 {
            rows.push(sheet.row(Vec::new(), None));
        }

        hunk_rows(sheet, &cells(file, hunk), hunk, &mut rows);
    }

    rows
}

/// The lines of HUNK without the indent all of them share.
fn cells(file: &FileDiff, hunk: &Hunk) -> Vec<Cell> {
    let indent = hunk
        .lines
        .iter()
        .filter(|line| !line.text.trim().is_empty())
        .map(|line| line.text.chars().take_while(|letter| *letter == ' ').count())
        .min()
        .unwrap_or(0);

    paint(file, hunk)
        .into_iter()
        .zip(&hunk.lines)
        .map(|(painted, line)| {
            let cut = indent.min(painted.chars.len());

            Cell {
                number: line.new.or(line.old),
                kind: line.kind,
                painted: Painted {
                    chars: untabbed(&painted.chars[cut..]),
                    marks: untabbed_marks(&painted, cut),
                },
            }
        })
        .collect()
}

fn untabbed(chars: &[(ratatui::style::Color, char)]) -> Vec<(ratatui::style::Color, char)> {
    chars
        .iter()
        .flat_map(|&(color, letter)| match letter {
            '\t' => vec![(color, ' '); 4],
            _ => vec![(color, letter)],
        })
        .collect()
}

fn untabbed_marks(painted: &Painted, cut: usize) -> Vec<bool> {
    painted.chars[cut..]
        .iter()
        .zip(&painted.marks[cut..])
        .flat_map(|(&(_, letter), &mark)| vec![mark; if letter == '\t' { 4 } else { 1 }])
        .collect()
}

fn cell_width(cell: &Cell) -> usize {
    cell.painted
        .chars
        .iter()
        .map(|&(_, letter)| letter.width().unwrap_or(0))
        .sum()
}

fn hunk_rows(sheet: &Sheet<'_>, cells: &[Cell], hunk: &Hunk, rows: &mut Vec<Row>) {
    let half = sheet.room.saturating_sub(MIDDLE) / 2;
    let text = half.saturating_sub(NUMBER);
    let wrapped = cells.iter().filter(|cell| cell_width(cell) > text).count();
    let changes = changes(hunk);
    let pairs = changes.iter().any(|&(_, removed, added)| removed > 0 && added > 0);
    let fits = sheet.room + 4 >= WIDE && (wrapped <= 1 || wrapped * WRAPS <= cells.len());

    if pairs && fits {
        pair_rows(sheet, cells, &changes, half, rows);
    } else {
        let alone = cells.iter().all(|cell| cell.kind == cells[0].kind);

        for cell in cells {
            single_rows(sheet, cell, alone, rows);
        }
    }
}

/// The changes of HUNK: (1st line, lines removed, lines added after them).
fn changes(hunk: &Hunk) -> Vec<(usize, usize, usize)> {
    let mut changes = Vec::new();
    let mut at = 0;

    while at < hunk.lines.len() {
        let (removed, added) = change_run(&hunk.lines, at);

        if removed + added > 0 {
            changes.push((at, removed, added));
        }

        at += (removed + added).max(1);
    }

    changes
}

/// Old left, new right, the lines of a change next to each other.
fn pair_rows(sheet: &Sheet<'_>, cells: &[Cell], changes: &[(usize, usize, usize)], half: usize, rows: &mut Vec<Row>) {
    let mut at = 0;

    while at < cells.len() {
        let change = changes.iter().find(|(start, _, _)| *start == at);

        let Some(&(_, removed, added)) = change else {
            halves(sheet, Some(&cells[at]), Some(&cells[at]), half, rows);
            at += 1;
            continue;
        };

        for i in 0..removed.max(added) {
            let old = (i < removed).then(|| &cells[at + i]);
            let new = (i < added).then(|| &cells[at + removed + i]);

            halves(sheet, old, new, half, rows);
        }

        at += removed + added;
    }
}

fn halves(sheet: &Sheet<'_>, old: Option<&Cell>, new: Option<&Cell>, half: usize, rows: &mut Vec<Row>) {
    let side = |cell: Option<&Cell>| cell.map_or_default(|cell| half_rows(cell, half));
    let (left, right) = (side(old), side(new));
    let number = new.or(old).and_then(|cell| cell.number);

    for i in 0..left.len().max(right.len()) {
        let blank = || vec![Span::raw(spaces(half))];
        let mut spans = left.get(i).cloned().unwrap_or_else(blank);

        spans.push(Span::raw(spaces(MIDDLE)));
        spans.extend(right.get(i).cloned().unwrap_or_default());
        rows.push(sheet.row(spans, number.filter(|_| i == 0)));
    }
}

fn half_rows(cell: &Cell, half: usize) -> Vec<Vec<Span<'static>>> {
    let room = half.saturating_sub(NUMBER);

    pieces(&cell.painted, room)
        .iter()
        .enumerate()
        .map(|(i, piece)| {
            let mut spans = vec![number_span(cell, i == 0)];

            spans.extend(painted_spans(piece, cell.kind, room));
            spans
        })
        .collect()
}

/// `  54 + text`; ALONE: every line of the hunk has this kind.
fn single_rows(sheet: &Sheet<'_>, cell: &Cell, alone: bool, rows: &mut Vec<Row>) {
    let sign = match cell.kind {
        Kind::Add => "+ ",
        Kind::Del => "− ",
        Kind::Ctx => "  ",
    };

    let room = sheet.room.saturating_sub(NUMBER + SIGN);

    // in a block of 1 kind the marks of changed words say nothing
    let kind = if alone { Kind::Ctx } else { cell.kind };

    for (i, piece) in pieces(&cell.painted, room).iter().enumerate() {
        let mut spans = vec![number_span(cell, i == 0), Span::styled(sign, number_style(cell.kind))];

        spans.extend(painted_spans(piece, kind, room));
        rows.push(sheet.row(spans, cell.number.filter(|_| i == 0)));
    }
}

fn number_style(kind: Kind) -> Style {
    match tints(kind).0 {
        Some(_) if kind == Kind::Add => theme::fg(theme::pal().success()),
        Some(_) => theme::fg(theme::pal().error()),
        None => theme::muted(),
    }
}

/// The line number, `↳` in its place on a wrapped row.
fn number_span(cell: &Cell, first: bool) -> Span<'static> {
    let text = match cell.number.filter(|_| first) {
        Some(number) => format!("{number:>4} "),
        None if first => spaces(NUMBER).into_owned(),
        None => "   ↳ ".into(),
    };

    Span::styled(text, number_style(cell.kind))
}

/// PAINTED in rows of ROOM columns, the wrapped ones 4 deeper than its 1st.
fn pieces(painted: &Painted, room: usize) -> Vec<Painted> {
    let indent = painted.chars.iter().take_while(|(_, letter)| *letter == ' ').count() + 4;
    let indent = if indent * 2 > room { 0 } else { indent };
    let mut pieces = vec![Painted::default()];
    let mut used = 0;

    for (&(color, letter), &mark) in painted.chars.iter().zip(&painted.marks) {
        let columns = letter.width().unwrap_or(0);

        if used + columns > room.max(1) {
            pieces.push(Painted {
                chars: vec![(color, ' '); indent],
                marks: vec![false; indent],
            });
            used = indent;
        }

        if let Some(piece) = pieces.last_mut() {
            piece.chars.push((color, letter));
            piece.marks.push(mark);
        }

        used += columns;
    }

    pieces
}

#[cfg(test)]
#[path = "chat_sections_diff_tests.rs"]
mod tests;
