use super::chat;
use crate::ui::markdown::Row;
use ratatui::text::{Line, Span};

/// The top row of a stream of TOTAL rows, BACK rows scrolled back, HEIGHT rows high, as (item, row in
/// the item). STARTS: the 1st row of each item.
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

/// The text columns of a stream ROW (chars, end exclusive): inside its box (right of the box's
/// 2 columns of padding) or right of its bar, trailing spaces off. None: a box's frame row (its
/// time, its name, its copy button).
pub(super) fn content_cols(row: &Row) -> Option<(usize, usize)> {
    if row.frame {
        return None;
    }

    let text: String = row.line.spans.iter().map(|span| span.content.as_ref()).collect();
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

        return Some((start, end.max(start)));
    }

    let Some(first) = chars.iter().position(|character| !character.is_whitespace()) else {
        return Some((0, 0));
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

    Some((start, end.max(start)))
}

/// Column range of the word at COL of TEXT.
pub(super) fn word_at(text: &str, col: u16) -> (u16, u16) {
    let chars: Vec<char> = text.chars().collect();
    let at = usize::from(col).min(chars.len().saturating_sub(1));
    let word = |ch: char| !ch.is_whitespace() && !"│┆▌┃".contains(ch);
    if chars.get(at).is_none_or(|ch| !word(*ch)) {
        return (col, col);
    }

    let start = (0..=at).rev().take_while(|&i| word(chars[i])).last().unwrap_or(at);
    let end = (at..chars.len()).take_while(|&i| word(chars[i])).last().unwrap_or(at);

    (start as u16, end as u16)
}

/// The time of a stream item (a search hit names a message by its time).
pub(super) fn item_ts(item: &chat::Item) -> Option<u64> {
    match item {
        chat::Item::Prompt { ts, .. } | chat::Item::Text { ts, .. } => Some(*ts),
        chat::Item::Message(message) => Some(message.ts),
        _ => None,
    }
}
