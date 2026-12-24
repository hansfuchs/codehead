//! ctrl+click on a URL anywhere on screen: read from the last drawn frame, joined when cut over 2+ rows.

use ratatui::buffer::Buffer;
use ratatui::layout::Position;
use ratatui::style::Modifier;

/// Max. blank columns between a text that is cut and the end of its column.
const EDGE: usize = 3;

/// Chars of a URL (RFC 3986 unreserved + reserved, `%`).
fn url_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || "-._~:/?#[]@!$&'()*+,;=%".contains(ch)
}

/// URL without the marks of the text around it; a `)` stays when the URL has its `(`.
pub(crate) fn trimmed(url: &str) -> &str {
    let mut url = url;

    loop {
        let marks = ['.', ',', ';', ':', '>', '"', '\'', ']', '!', '?'];
        let cut = url.trim_end_matches(marks);
        let open = cut.matches(')').count() > cut.matches('(').count();

        let cut = if open {
            cut.strip_suffix(')').unwrap_or(cut)
        } else {
            cut
        };
        if cut.len() == url.len() {
            return url;
        }

        url = cut;
    }
}

/// The text of row Y of BUF as chars, 1 per cell (wide chars: their 2nd cell skipped).
fn row(buf: &Buffer, y: u16) -> Vec<char> {
    let area = buf.area;

    (area.x..area.right())
        .map(|x| {
            let text = buf[(x, y)].symbol();
            let mut it = text.chars();

            match (it.next(), it.next()) {
                (Some(ch), None) => ch,
                (None, _) => ' ',
                // a grapheme of 2+ chars: 0 URL char
                _ => '\u{fffd}',
            }
        })
        .collect()
}

/// The run of URL chars in CHARS around column C: (start, end), end exclusive.
fn run(chars: &[char], col: usize) -> Option<(usize, usize)> {
    if !chars.get(col).copied().is_some_and(url_char) {
        return None;
    }

    let mut start = col;

    while start > 0 && url_char(chars[start - 1]) {
        start -= 1;
    }

    let mut end = col + 1;

    while end < chars.len() && url_char(chars[end]) {
        end += 1;
    }

    Some((start, end))
}

/// The 1st run of URL chars of CHARS (a wrapped row's start: after its margin).
fn first_run(chars: &[char]) -> Option<(usize, usize)> {
    let start = chars.iter().position(|ch| url_char(*ch) && !matches!(ch, '│' | '┆'))?;

    run(chars, start)
}

/// The last run of CHARS (a row that goes on below).
fn last_run(chars: &[char]) -> Option<(usize, usize)> {
    let end = chars.iter().rposition(|ch| url_char(*ch))?;

    run(chars, end)
}

/// The run touches the row's text end (0 non-blank cell after it but a frame / scroll bar).
fn at_end(chars: &[char], end: usize) -> bool {
    chars[end..]
        .iter()
        .all(|ch| ch.is_whitespace() || matches!(ch, '│' | '┃' | '▐' | '█' | '░' | '┆'))
}

/// The URL of row Y that ends at column END goes on in the next row, whose run starts at column NEXT.
fn goes_on(buf: &Buffer, y: u16, end: usize, next: usize) -> bool {
    let area = buf.area;
    let cell = |x: usize, y: u16| &buf[(area.x + x as u16, y)];
    let last = cell(end - 1, y);
    let underlined = |x, y| cell(x, y).modifier.contains(Modifier::UNDERLINED);

    // a link has a look of its own: the rest of it has it too
    if underlined(end - 1, y) {
        return underlined(next, y + 1);
    }

    // plain text: cut only where its column ends (a code block: its background)
    let room = (end..area.width as usize)
        .take_while(|&x| cell(x, y).symbol().trim().is_empty() && cell(x, y).bg == last.bg)
        .count();

    room <= EDGE
}

/// The URL at AT in BUF, joined with the rows above / below when cut at a row end. Trailing `.,;:)'` drop.
pub(crate) fn at(buf: &Buffer, at: Position) -> Option<String> {
    let area = buf.area;
    if !area.contains(at) {
        return None;
    }

    let y = at.y;
    let chars = row(buf, y);
    let (start, end) = run(&chars, (at.x - area.x) as usize)?;
    let mut text: String = chars[start..end].iter().collect();

    // the rows above: while the run starts its row and the row above ends in a run
    let mut yy = y;
    let mut start_of_row = first_run(&chars).is_some_and(|first| first.0 == start);

    while start_of_row && yy > area.y && !text.contains("://") {
        let up = row(buf, yy - 1);
        let Some((ps, pe)) = last_run(&up) else { break };
        if !at_end(&up, pe) || !goes_on(buf, yy - 1, pe, first_run(&row(buf, yy)).map_or(0, |first| first.0)) {
            break;
        }

        let piece: String = up[ps..pe].iter().collect();

        text = piece + &text;
        yy -= 1;
        start_of_row = first_run(&up).is_some_and(|first| first.0 == ps);
    }

    // the rows below: while the run ends its row
    let mut yy = y;
    let mut ends_row = at_end(&chars, end);

    while ends_row && yy + 1 < area.bottom() {
        let down = row(buf, yy + 1);
        let Some((ns, ne)) = first_run(&down) else { break };
        let piece: String = down[ns..ne].iter().collect();

        // a URL-like piece (or a cut right after a URL separator) goes on the URL; a new URL or a plain word does not
        let urlish = piece.contains(['/', '?', '=', '&', '#', '%', '_', '~'])
            || text.ends_with(['/', '-', '_', '.', '=', '&', '?', '#']);
        if piece.contains("://") || !urlish || !goes_on(buf, yy, last_run(&row(buf, yy)).map_or(1, |last| last.1), ns) {
            break;
        }

        text.push_str(&piece);
        yy += 1;
        ends_row = at_end(&down, ne);
    }

    let i = text.find("https://").or_else(|| text.find("http://"))?;
    let url = trimmed(&text[i..]);

    (url.len() > "https://".len()).then(|| url.to_string())
}

#[cfg(test)]
#[path = "urls_tests.rs"]
mod tests;
