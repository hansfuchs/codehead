//! The open rows of a change call (`Edit`, `MultiEdit`, `Write`): its file change in the changes
//! view's look: 1 box per file, the sign column, syntax colors, the changed words on a tint.
//! 0 line numbers: a call holds the changed text, not where the text lies in the file.

use ratatui::text::Line;
use unicode_width::UnicodeWidthStr;

use super::calls::CALL_CODE_LINES;
use super::{Call, Row, Span, theme};
use crate::domain::changes::{DLine, FileDiff, Hunk, Kind, Status};
use crate::ui::diff_paint::{paint, painted_spans, sign_span};

/// Old lines × new lines up to which an edit gets a line diff (above: all removed, all added).
const MAX_CELLS: usize = 40_000;
/// Columns a change box needs at least.
const MIN_WIDTH: usize = 24;

/// The file change of CALL as a box in WIDTH, MARGIN before each row; None: 0 change call, or
/// 0 room.
pub(super) fn change_rows(call: &Call, width: usize, margin: &[Span<'static>]) -> Option<Vec<Row>> {
    let file = file_diff(call)?;
    let margin_width: usize = margin.iter().map(|span| span.content.width()).sum();
    let box_width = width.saturating_sub(margin_width);

    if box_width < MIN_WIDTH {
        return None;
    }

    let inner = box_width - 4;
    let total: usize = file.hunks.iter().map(|hunk| hunk.lines.len()).sum();
    let mut rows = vec![head_row(&file, box_width, margin)];
    let mut left = CALL_CODE_LINES;

    for (i, hunk) in file.hunks.iter().enumerate() {
        if left == 0 {
            break;
        }

        if i > 0 {
            rows.push(framed(margin, inner, vec![Span::styled("⋯", theme::muted())]));
        }

        // the lines in view only: 0 syntax pass over the rest of a long file
        let shown = Hunk {
            lines: hunk.lines.iter().take(left).cloned().collect(),
            ..hunk.clone()
        };

        left -= shown.lines.len();
        rows.extend(hunk_rows(&file, &shown, inner, margin));
    }

    if total > CALL_CODE_LINES {
        let note = format!("… {} more lines", total - CALL_CODE_LINES);

        rows.push(framed(margin, inner, vec![Span::styled(note, theme::muted())]));
    }

    Some(rows)
}

fn hunk_rows(file: &FileDiff, hunk: &Hunk, inner: usize, margin: &[Span<'static>]) -> Vec<Row> {
    let painted = paint(file, hunk);

    hunk.lines
        .iter()
        .zip(&painted)
        .map(|(line, painted_line)| {
            let mut spans = vec![sign_span(line.kind)];

            spans.extend(painted_spans(painted_line, line.kind, inner.saturating_sub(3)));
            framed(margin, inner, spans)
        })
        .collect()
}

/// A row of the box: the spans padded to INNER columns, 2 columns left and right of them, on
/// the box's bg (a painted span keeps its own).
fn framed(margin: &[Span<'static>], inner: usize, spans: Vec<Span<'static>>) -> Row {
    let used: usize = spans.iter().map(|span| span.content.width()).sum();
    let mut line = margin.to_vec();

    line.push(Span::raw("  "));
    line.extend(spans);
    line.push(Span::raw(" ".repeat(inner.saturating_sub(used) + 2)));

    on_bg(line, margin.len(), theme::section())
}

/// The spans of LINE from SKIP on, on BG where they have 0 bg of their own.
fn on_bg(mut line: Vec<Span<'static>>, skip: usize, bg: ratatui::style::Color) -> Row {
    for span in line.iter_mut().skip(skip) {
        span.style.bg = span.style.bg.or(Some(bg));
    }

    Row::plain(Line::from(line))
}

/// ` path        new · +3 −2 `, a solid band.
fn head_row(file: &FileDiff, box_width: usize, margin: &[Span<'static>]) -> Row {
    let tag = if file.status == Status::New { "write · " } else { "" };
    let right = format!("{tag}+{} −{} ", file.add, file.del);
    let room = box_width.saturating_sub(right.width() + 3);
    let path = tail_fit(&file.path, room);
    let gap = box_width.saturating_sub(1 + path.width() + right.width());
    let mut line = margin.to_vec();

    line.push(Span::styled(format!(" {path}"), theme::bold()));
    line.push(Span::raw(" ".repeat(gap)));
    line.push(Span::styled(right, theme::muted()));

    on_bg(line, margin.len(), theme::pal().surface0)
}

/// The end of PATH in ROOM columns (`…` at the cut): the file name stays.
fn tail_fit(path: &str, room: usize) -> String {
    if path.width() <= room {
        return path.to_string();
    }

    let keep = room.saturating_sub(1);
    let skip = path.chars().count().saturating_sub(keep);

    format!("…{}", path.chars().skip(skip).collect::<String>())
}

/// The change of CALL: 1 hunk per edit, a written file as added lines.
fn file_diff(call: &Call) -> Option<FileDiff> {
    let text = |value: &serde_json::Value, key: &str| value[key].as_str().map(String::from);
    let mut file = FileDiff::new(text(&call.input, "file_path")?);

    let edit = |value: &serde_json::Value| {
        Some(Hunk {
            lines: line_diff(&text(value, "old_string")?, &text(value, "new_string")?),
            ..Hunk::default()
        })
    };

    match call.name.as_str() {
        "Edit" => file.hunks.extend(edit(&call.input)),
        "MultiEdit" => file
            .hunks
            .extend(call.input["edits"].as_array()?.iter().filter_map(edit)),
        "Write" => {
            file.status = Status::New;
            file.hunks.push(Hunk {
                lines: line_diff("", &text(&call.input, "content")?),
                ..Hunk::default()
            });
        }
        _ => return None,
    }

    file.seal();

    (!file.hunks.is_empty()).then_some(file)
}

/// OLD → NEW as diff lines: the lines both hold stay context.
fn line_diff(old: &str, new: &str) -> Vec<DLine> {
    let (old, new): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());

    let line = |kind: Kind, text: &str| DLine {
        kind,
        old: None,
        new: None,
        text: text.replace('\t', "    "),
    };

    if old.len() * new.len() > MAX_CELLS {
        let removed = old.iter().map(|text| line(Kind::Del, text));

        return removed.chain(new.iter().map(|text| line(Kind::Add, text))).collect();
    }

    let common = common_lengths(&old, &new);
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::new();

    while i < old.len() || j < new.len() {
        if i < old.len() && j < new.len() && old[i] == new[j] {
            out.push(line(Kind::Ctx, old[i]));
            i += 1;
            j += 1;
        } else if i < old.len() && (j == new.len() || common[i + 1][j] >= common[i][j + 1]) {
            out.push(line(Kind::Del, old[i]));
            i += 1;
        } else {
            out.push(line(Kind::Add, new[j]));
            j += 1;
        }
    }

    out
}

/// Per (i, j): the lines `old[i..]` and `new[j..]` share in order (their longest common run).
fn common_lengths(old: &[&str], new: &[&str]) -> Vec<Vec<u32>> {
    let mut common = vec![vec![0u32; new.len() + 1]; old.len() + 1];

    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            let skipped = common[i + 1][j].max(common[i][j + 1]);

            let same = u32::from(old[i] == new[j]) * (common[i + 1][j + 1] + 1);

            common[i][j] = same.max(skipped);
        }
    }

    common
}

#[cfg(test)]
#[path = "chat_change_rows_tests.rs"]
mod tests;
