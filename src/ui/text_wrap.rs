//! Prose in rows of max. a width: breaks between words, a word wider than a row breaks hard.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// TEXT in rows of max. WIDTH display columns. Each `\n` starts a row; an empty line stays an
/// empty row; a line's indent repeats on each of its rows. 0 width: 0 rows.
pub(crate) fn rows(text: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return Vec::new();
    }

    let mut out = Vec::new();

    for line in text.lines() {
        line_rows(line, width, &mut out);
    }

    out
}

/// `rows`, max. MAX rows: a cut text ends in `…` on its last row.
pub(crate) fn rows_max(text: &str, width: usize, max: usize) -> Vec<String> {
    let mut out = rows(text, width);
    if out.len() <= max {
        return out;
    }

    out.truncate(max);

    if let Some(last) = out.last_mut() {
        *last = crate::ui::thread_card::fit(&format!("{last}…"), width);
    }

    out
}

/// TEXT on the last rows of AREA (max. MAX, wrapped), over what AREA shows there: a status or
/// an error under a form.
pub(crate) fn draw_foot(frame: &mut Frame, area: Rect, text: &str, style: Style, max: usize) {
    let rows = rows_max(text, usize::from(area.width), max);
    let height = (rows.len() as u16).min(area.height);
    let foot = Rect {
        y: area.bottom() - height,
        height,
        ..area
    };

    frame.render_widget(Clear, foot);
    frame.render_widget(
        Paragraph::new(rows.into_iter().map(|row| Line::styled(row, style)).collect::<Vec<_>>()),
        foot,
    );
}

/// The last WIDTH columns of TEXT (`…` in front when cut): a path keeps its file name.
pub(crate) fn tail(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_string();
    }

    let mut out: Vec<char> = Vec::new();
    let mut used = 1;

    for character in text.chars().rev() {
        let char_width = character.width().unwrap_or(0);
        if used + char_width > width {
            break;
        }

        used += char_width;
        out.push(character);
    }

    out.push('…');

    out.iter().rev().collect()
}

fn line_rows(line: &str, width: usize, out: &mut Vec<String>) {
    let indent_len = line.len() - line.trim_start().len();

    let indent = if indent_len < width / 2 {
        &line[..indent_len]
    } else {
        ""
    };

    let room = width - indent.width();
    let first = out.len();
    let mut row = String::new();

    for word in line.split_whitespace() {
        if !row.is_empty() && row.width() + 1 + word.width() <= room {
            row.push(' ');
            row.push_str(word);
            continue;
        }

        if !row.is_empty() {
            out.push(std::mem::take(&mut row));
        }

        row = hard_break(word, room, out);
    }

    if !row.is_empty() || line.trim().is_empty() {
        out.push(row);
    }

    for row in &mut out[first..] {
        if !row.is_empty() {
            row.insert_str(0, indent);
        }
    }
}

/// WORD cut into full rows of WIDTH columns (pushed to OUT); the rest comes back.
fn hard_break(word: &str, width: usize, out: &mut Vec<String>) -> String {
    let mut row = String::new();
    let mut used = 0;

    for character in word.chars() {
        let columns = character.width().unwrap_or(0);

        if used + columns > width && !row.is_empty() {
            out.push(std::mem::take(&mut row));
            used = 0;
        }

        row.push(character);
        used += columns;
    }

    row
}

#[cfg(test)]
#[path = "text_wrap_tests.rs"]
mod tests;

/// LEFT cut to ROOM columns, its last char `…` when cut.
pub(crate) fn cut_spans(left: Vec<Span<'static>>, room: usize) -> Vec<Span<'static>> {
    if left.iter().map(|span| span.content.width()).sum::<usize>() <= room {
        return left;
    }

    if room == 0 {
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut used = 0;

    for span in left {
        let sw = span.content.width();

        if used + sw < room {
            used += sw;
            out.push(span);
            continue;
        }

        let mut text = cut_span_text(&span, room, &mut used);

        text.push('…');
        out.push(Span::styled(text, span.style));
        break;
    }

    out
}

fn cut_span_text(span: &Span<'static>, room: usize, used: &mut usize) -> String {
    let mut text = String::new();

    for character in span.content.chars() {
        let width = character.width().unwrap_or(0);
        if *used + width + 1 > room {
            break;
        }

        *used += width;
        text.push(character);
    }

    text
}
