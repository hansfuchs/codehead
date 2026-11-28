//! Padding for drawn rows: the width a row takes, runs of spaces from 1 static string.

use std::borrow::Cow;

use ratatui::text::Line;
use unicode_width::UnicodeWidthStr;

const SPACES: &str = match std::str::from_utf8(&[b' '; 512]) {
    Ok(spaces) => spaces,
    Err(_) => "",
};

/// COUNT spaces: borrowed up to 512, owned above.
pub(crate) fn spaces(count: usize) -> Cow<'static, str> {
    match SPACES.get(..count) {
        Some(run) => Cow::Borrowed(run),
        None => Cow::Owned(" ".repeat(count)),
    }
}

/// The columns LINE takes. Printable ASCII counts its bytes (most chat rows, 1 scan instead of a
/// width lookup per char); other text goes through `unicode_width`.
pub(crate) fn width(line: &Line) -> usize {
    line.spans
        .iter()
        .map(|span| {
            let text = span.content.as_ref();

            if text.bytes().all(|byte| (0x20..0x7f).contains(&byte)) {
                text.len()
            } else {
                text.width()
            }
        })
        .sum()
}

#[cfg(test)]
#[path = "padding_tests.rs"]
mod tests;
