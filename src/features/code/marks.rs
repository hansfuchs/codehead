//! Where the lines of a file are on an editor's screen. No editor says it: a file's lines are
//! found by their text, next to a row that names the file. A file that is not found for sure
//! is not marked.

use std::collections::HashMap;
use std::path::Path;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

/// The chars of a line that tell it from the others.
const KEY: usize = 20;
/// A shorter line (`}`) tells nothing.
const SHORT: usize = 4;
/// The lines that must be found before a pane counts as the file's.
const FOUND: usize = 3;
/// The widest row of line numbers and signs left of the text.
const GUTTER: usize = 14;

/// A file's lines, as an editor shows them: 0 indent guides, 1 space for many.
#[derive(Debug)]
pub(super) struct Text {
    lines: Vec<String>,
    /// The lines only 1 line of the file starts like.
    unique: HashMap<String, usize>,
}

impl Text {
    pub(super) fn new(text: &str) -> Self {
        let lines: Vec<String> = text.lines().map(|line| plain(line.chars())).collect();
        let mut seen: HashMap<String, Option<usize>> = HashMap::new();

        for (at, line) in lines.iter().enumerate().filter(|(_, line)| line.len() >= SHORT) {
            seen.entry(key(line))
                .and_modify(|found| *found = None)
                .or_insert(Some(at));
        }

        let unique = seen.into_iter().filter_map(|(key, at)| Some((key, at?))).collect();

        Self { lines, unique }
    }

    fn at(&self, row: &str) -> Option<usize> {
        self.unique.get(&key(row)).copied()
    }
}

fn key(line: &str) -> String {
    line.chars().take(KEY).collect()
}

fn plain(chars: impl Iterator<Item = char>) -> String {
    let text: String = chars
        .map(|shown| {
            if "│╎▏┊┆↪".contains(shown) {
                ' '
            } else {
                shown
            }
        })
        .collect();

    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A pane that shows a file.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Seen {
    pub x: u16,
    pub width: u16,
    /// Its rows with the line each shows (1-based).
    pub rows: Vec<(u16, u32)>,
    /// The row that names the file.
    pub status: u16,
}

/// The panes of AREA of BUF that show FILE with the lines of TEXT.
pub(super) fn find(buf: &Buffer, area: Rect, file: &Path, text: &Text) -> Vec<Seen> {
    let Some(name) = file.file_name().map(|name| name.to_string_lossy().into_owned()) else {
        return Vec::new();
    };

    let screen: Vec<Vec<char>> = (area.top()..area.bottom()).map(|y| row(buf, area, y)).collect();

    panes(&screen)
        .into_iter()
        .flat_map(|(left, right)| stacked(&screen, left, right, &name, text))
        .map(|seen| Seen {
            x: seen.x + area.x,
            width: seen.width,
            rows: seen.rows.into_iter().map(|(y, line)| (y + area.y, line)).collect(),
            status: seen.status + area.y,
        })
        .collect()
}

fn row(buf: &Buffer, area: Rect, y: u16) -> Vec<char> {
    (area.left()..area.right())
        .map(|x| buf[(x, y)].symbol().chars().next().unwrap_or(' '))
        .collect()
}

/// The columns (from, to) between the editor's vertical splits.
fn panes(screen: &[Vec<char>]) -> Vec<(usize, usize)> {
    let width = screen.first().map_or(0, Vec::len);

    let split = |column: usize| {
        let lines = screen.iter().filter(|row| row[column] == '│').count();

        lines * 5 >= screen.len() * 4
    };

    let mut edges: Vec<usize> = (0..width).filter(|column| split(*column)).collect();

    edges.push(width);

    edges
        .iter()
        .scan(0, |left, edge| Some((std::mem::replace(left, edge + 1), *edge)))
        .filter(|(left, right)| right > left)
        .collect()
}

/// The panes between columns LEFT and RIGHT, 1 over the other, whose status row has NAME.
fn stacked(screen: &[Vec<char>], left: usize, right: usize, name: &str, text: &Text) -> Vec<Seen> {
    let cut = |y: usize, from: usize| plain(screen[y][from.min(right)..right].iter().copied());
    let named = |y: &usize| cut(*y, left).contains(name);

    let mut top = 0;
    let mut found = Vec::new();

    for status in (0..screen.len()).filter(named) {
        let rows = lines(top..status, text, |y, gutter| cut(y, left + gutter));
        // a line of the code can name the file too
        if rows.is_empty() {
            continue;
        }

        found.push(Seen {
            x: left as u16,
            width: (right - left) as u16,
            rows,
            status: status as u16,
        });

        top = status + 1;
    }

    found
}

/// The rows of RANGE that show lines of TEXT, with their line; CUT: a row's text without its gutter.
fn lines(range: std::ops::Range<usize>, text: &Text, cut: impl Fn(usize, usize) -> String) -> Vec<(u16, u32)> {
    let anchors = |gutter: usize| -> Vec<(usize, usize)> {
        range
            .clone()
            .filter_map(|y| text.at(&cut(y, gutter)).map(|line| (y, line)))
            .collect()
    };
    let Some((gutter, anchors)) = (0..=GUTTER)
        .map(|gutter| (gutter, anchors(gutter)))
        .max_by_key(|(gutter, found)| (found.len(), GUTTER - gutter))
    else {
        return Vec::new();
    };
    if anchors.is_empty() || anchors.len() < FOUND.min(text.unique.len()) {
        return Vec::new();
    }

    let mut rows: Vec<(usize, usize)> = Vec::new();

    for (at, (y, line)) in anchors.iter().enumerate() {
        if at == 0 {
            let mut above = extend((range.start..*y).rev(), *line, text, &cut, gutter, false);

            above.reverse();
            rows.extend(above);
        }

        let below = anchors.get(at + 1).map_or(range.end, |(next, _)| *next);

        rows.push((*y, *line));
        rows.extend(extend(y + 1..below, *line, text, &cut, gutter, true));
    }

    rows.into_iter().map(|(y, line)| (y as u16, line as u32 + 1)).collect()
}

/// ROWS next to LINE, as long as each shows the next line (DOWN) or the one before.
fn extend(
    rows: impl Iterator<Item = usize>,
    line: usize,
    text: &Text,
    cut: &impl Fn(usize, usize) -> String,
    gutter: usize,
    down: bool,
) -> Vec<(usize, usize)> {
    let mut line = line;
    let mut found = Vec::new();

    for y in rows {
        let row = cut(y, gutter);
        let next = if down { Some(line + 1) } else { line.checked_sub(1) };

        if let Some(next) = next.filter(|next| text.lines.get(*next).is_some_and(|text| same(text, &row))) {
            line = next;
        } else if row.len() < SHORT || !text.lines[line].contains(&row) {
            // not the rest of a long line either
            break;
        }

        found.push((y, line));
    }

    found
}

/// ROW shows LINE: cut at the pane's edge, or with an editor's note behind it.
fn same(line: &str, row: &str) -> bool {
    if line.is_empty() || row.is_empty() {
        return line == row;
    }

    line.starts_with(row) || row.starts_with(line)
}

/// What 1 edit did to a file.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Edit {
    /// The changed lines as they are now (1-based); only removed ones: the line after them.
    pub first: u32,
    pub last: u32,
    pub added: usize,
    pub removed: usize,
}

// shortcut: 1 block from the first to the last changed line; a real diff once an edit tool
// changes places far apart in 1 call.
pub(super) fn changed(before: &str, after: &str) -> Edit {
    let (old, new): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    let least = old.len().min(new.len());
    let head = (0..least).take_while(|at| old[*at] == new[*at]).count();

    let tail = (1..=least - head)
        .take_while(|back| old[old.len() - back] == new[new.len() - back])
        .count();

    let first = head as u32 + 1;

    Edit {
        first,
        last: ((new.len() - tail) as u32).max(first),
        added: new.len() - tail - head,
        removed: old.len() - tail - head,
    }
}

#[cfg(test)]
#[path = "code_marks_tests.rs"]
mod tests;
