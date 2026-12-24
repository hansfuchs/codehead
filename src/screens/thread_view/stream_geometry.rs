use super::chat;
use crate::ui::markdown::Row;
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

/// The top row of a stream scrolled BACK rows, as (item, row in the item). STARTS: the 1st row of each item.
pub(super) fn top_anchor(starts: &[usize], total: usize, back: usize, height: usize) -> Option<(usize, usize)> {
    let top = total.saturating_sub(back).saturating_sub(height);
    let item = starts.partition_point(|&start| start <= top).checked_sub(1)?;

    Some((item, top - starts[item]))
}

/// `back` that puts ANCHOR (item, row in the item) on the top row again: 0 at the bottom.
pub(super) fn back_for(starts: &[usize], total: usize, (item, off): (usize, usize), height: usize) -> usize {
    let Some(&start) = starts.get(item) else { return 0 };

    // a folded item: its last row
    let next = starts.get(item + 1).copied().unwrap_or(total);
    let top = (start + off).min(next.saturating_sub(1).max(start));

    total.saturating_sub(top + height)
}

/// The columns LINE is drawn in (end exclusive): its box (its bg), else its text.
pub(super) fn drawn_cols(line: &Line) -> std::ops::Range<u16> {
    let blank = |span: &&Span| span.content.trim().is_empty() && span.style.bg.is_none();
    let width = |spans: &mut dyn Iterator<Item = &Span>| spans.map(Span::width).sum::<usize>() as u16;
    let start = width(&mut line.spans.iter().take_while(blank));
    let after = width(&mut line.spans.iter().rev().take_while(blank));
    let end = (line.width() as u16).saturating_sub(after);

    start.min(end)..end
}

/// The screen columns of a stream ROW's text (end exclusive), trailing spaces off. None: a box's frame row.
pub(super) fn content_cols(row: &Row) -> Option<(usize, usize)> {
    if row.frame {
        return None;
    }

    let text: String = row.line.spans.iter().map(|span| span.content.as_ref()).collect();
    let (start, end) = content_chars(row, &text);

    let column = |count: usize| {
        let before: String = text.chars().take(count).collect();

        before.width()
    };

    Some((column(start), column(end)))
}

/// The same in chars of the row's TEXT.
fn content_chars(row: &Row, text: &str) -> (usize, usize) {
    let chars: Vec<char> = text.chars().collect();
    let bar = |character: char| "│┃▌┆".contains(character);
    let blank = |span: &&Span| span.content.trim().is_empty();
    let mut spans = row
        .line
        .spans
        .iter()
        .skip_while(|span| blank(span) && span.style.bg.is_none());

    // a box row: its padding (blank, on the box's bg) on the left, its bg to its right end
    let boxed = spans.next().is_some_and(|span| blank(&span) && span.style.bg.is_some())
        && row.line.spans.last().is_some_and(|span| span.style.bg.is_some());

    if boxed {
        let pad: usize = row
            .line
            .spans
            .iter()
            .take_while(|span| blank(span) && span.style.bg.is_none())
            .map(|span| span.content.chars().count())
            .sum();
        let start = (pad + 2).min(chars.len());
        let end = chars
            .iter()
            .rposition(|character| !character.is_whitespace())
            .map_or(start, |last| last + 1);

        return (start, end.max(start));
    }

    let Some(first) = chars.iter().position(|character| !character.is_whitespace()) else {
        return (0, 0);
    };

    let start = if bar(chars[first]) {
        first + 1 + usize::from(chars.get(first + 1) == Some(&' '))
    } else {
        0
    };

    let last = chars
        .iter()
        .rposition(|character| !character.is_whitespace())
        .unwrap_or(first);

    let mut end = if last > first && bar(chars[last]) {
        last
    } else {
        last + 1
    };

    while end > start && chars[end - 1] == ' ' {
        end -= 1;
    }

    (start, end.max(start))
}

/// The chars of TEXT, each with its screen column (a wide char takes 2, an accent of its own 0).
fn columns(text: &str) -> impl Iterator<Item = (usize, char)> {
    text.char_indices()
        .map(|(at, character)| (text[..at].width(), character))
}

/// The part of TEXT in the screen COLUMNS.
pub(super) fn cut_columns(text: &str, range: std::ops::Range<usize>) -> String {
    columns(text)
        .filter(|(column, _)| range.contains(column))
        .map(|(_, character)| character)
        .collect()
}

/// Column range of the word at COL of TEXT.
pub(super) fn word_at(text: &str, col: u16) -> (u16, u16) {
    let (starts, chars): (Vec<usize>, Vec<char>) = columns(text).unzip();
    let at = starts
        .partition_point(|&start| start <= usize::from(col))
        .saturating_sub(1);
    let word = |ch: char| !ch.is_whitespace() && !"│┆▌┃".contains(ch);
    if chars.get(at).is_none_or(|ch| !word(*ch)) {
        return (col, col);
    }

    let start = (0..=at).rev().take_while(|&i| word(chars[i])).last().unwrap_or(at);
    let end = (at..chars.len()).take_while(|&i| word(chars[i])).last().unwrap_or(at);

    (starts[start] as u16, starts[end] as u16)
}

/// The time of a stream item (a search hit names a message by its time).
pub(super) fn item_ts(item: &chat::Item) -> Option<u64> {
    match item {
        chat::Item::Prompt { ts, .. } | chat::Item::Text { ts, .. } => Some(*ts),
        chat::Item::Message(message) => Some(message.ts),
        _ => None,
    }
}
