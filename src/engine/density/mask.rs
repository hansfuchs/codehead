//! Which lines start inside a string, block comment or heredoc: a blank line there changes what the program does.

use std::sync::LazyLock;

use regex::Regex;

/// `//` line and `/* */` block comments.
pub(crate) const SLASH: u16 = 1;
/// `#` line comments.
pub(crate) const HASH: u16 = 1 << 1;
/// `"""` and `'''` strings.
pub(crate) const TRIPLE: u16 = 1 << 2;
/// `` ` `` strings (template literals, Go raw strings, shell substitution).
pub(crate) const BACKTICK: u16 = 1 << 3;
/// Rust raw strings: `r"…"`, `r#"…"#`.
pub(crate) const RAW: u16 = 1 << 4;
/// `'x'` is a char literal, a lone `'` a lifetime: never a string.
pub(crate) const CHAR: u16 = 1 << 5;
/// `"…"` and `'…'` strings go on past the end of the line.
pub(crate) const SPANS: u16 = 1 << 6;
/// `<<WORD` heredocs.
pub(crate) const HEREDOC: u16 = 1 << 7;
/// `\` in `'…'` escapes 0 (shell).
pub(crate) const VERBATIM_SINGLE: u16 = 1 << 8;

static HEREDOC_START: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"<<[-~]?\s*['"]?([A-Za-z_]\w*)['"]?"#).expect("heredoc regex"));

#[derive(Clone, Debug, PartialEq)]
enum State {
    Code,
    Block,
    Quote { close: String, escapes: bool, spans: bool },
    Heredoc(String),
}

/// Per line: true when it starts inside a string, block comment or heredoc of SYNTAX (the flags above).
pub(crate) fn masked(lines: &[&str], syntax: u16) -> Vec<bool> {
    starts(lines, syntax, |state| *state != State::Code)
}

/// Per line of LINES: true when the line starts inside a string or heredoc of SYNTAX.
pub(crate) fn in_string(lines: &[&str], syntax: u16) -> Vec<bool> {
    starts(lines, syntax, |state| {
        matches!(state, State::Quote { .. } | State::Heredoc(_))
    })
}

fn starts(lines: &[&str], syntax: u16, inside: fn(&State) -> bool) -> Vec<bool> {
    let mut state = State::Code;

    lines
        .iter()
        .enumerate()
        .map(|(row, line)| {
            let at_start = inside(&state);

            scan_line(line, &mut state, syntax);

            // Ruby's `list << item` is no heredoc: a real one has its end word on a later line
            if let State::Heredoc(word) = &state
                && !ends_later(word, &lines[row..])
            {
                state = State::Code;
            }

            at_start
        })
        .collect()
}

/// A line after the 1st of LINES is WORD alone.
fn ends_later(word: &str, lines: &[&str]) -> bool {
    lines.iter().skip(1).any(|line| line.trim() == word)
}

fn scan_line(line: &str, state: &mut State, syntax: u16) {
    if let State::Heredoc(word) = state {
        if line.trim() == word {
            *state = State::Code;
        }

        return;
    }

    let bytes = line.as_bytes();
    let mut at = 0;

    while at < bytes.len() {
        at = match state {
            State::Code => code_step(bytes, at, state, syntax),
            State::Block => find(bytes, at, b"*/").map_or(bytes.len(), |end| {
                *state = State::Code;
                end + 2
            }),
            State::Quote { .. } => quote_step(bytes, at, state),
            State::Heredoc(_) => bytes.len(),
        };
    }

    if let State::Quote { spans: false, .. } = state {
        *state = State::Code;
    }

    if *state == State::Code
        && syntax & HEREDOC != 0
        && let Some(found) = HEREDOC_START.captures(line)
    {
        *state = State::Heredoc(found[1].to_string());
    }
}

/// The step at AT in code: the index after what starts there.
fn code_step(bytes: &[u8], at: usize, state: &mut State, syntax: u16) -> usize {
    let rest = &bytes[at..];
    let after_space = at == 0 || bytes[at - 1].is_ascii_whitespace();

    if syntax & SLASH != 0 && rest.starts_with(b"//") {
        return bytes.len();
    }

    if syntax & SLASH != 0 && rest.starts_with(b"/*") {
        *state = State::Block;
        return at + 2;
    }

    if syntax & HASH != 0 && rest[0] == b'#' && after_space && rest.get(1) != Some(&b'{') {
        return bytes.len();
    }

    if syntax & TRIPLE != 0 && (rest.starts_with(b"\"\"\"") || rest.starts_with(b"'''")) {
        return open(state, &String::from_utf8_lossy(&rest[..3]), true, true, at + 3);
    }

    if syntax & RAW != 0
        && let Some(len) = raw_start(bytes, at)
    {
        let hashes = "#".repeat(len - 2);

        return open(state, &format!("\"{hashes}"), false, true, at + len);
    }

    quote_step_code(bytes, at, state, syntax)
}

fn quote_step_code(bytes: &[u8], at: usize, state: &mut State, syntax: u16) -> usize {
    let spans = syntax & SPANS != 0;

    match bytes[at] {
        b'`' if syntax & BACKTICK != 0 => open(state, "`", true, true, at + 1),
        b'"' => open(state, "\"", true, spans, at + 1),
        b'\'' if syntax & CHAR != 0 => at + char_len(&bytes[at..]),
        b'\'' => open(state, "'", syntax & VERBATIM_SINGLE == 0, spans, at + 1),
        _ => at + 1,
    }
}

fn open(state: &mut State, close: &str, escapes: bool, spans: bool, next: usize) -> usize {
    *state = State::Quote {
        close: close.to_string(),
        escapes,
        spans,
    };

    next
}

/// The step at AT inside the string of STATE.
fn quote_step(bytes: &[u8], at: usize, state: &mut State) -> usize {
    let State::Quote { close, escapes, .. } = state else {
        return at + 1;
    };
    if *escapes && bytes[at] == b'\\' {
        return at + 2;
    }

    if bytes[at..].starts_with(close.as_bytes()) {
        let len = close.len();

        *state = State::Code;
        return at + len;
    }

    at + 1
}

/// Length of `r"` / `r#"` / `br##"` … at AT: `r`, the hashes, the quote. None: 0 raw string.
fn raw_start(bytes: &[u8], at: usize) -> Option<usize> {
    let ident_before = at > 0 && (bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_');
    let byte_prefix = at > 0 && bytes[at - 1] == b'b' && (at < 2 || !bytes[at - 2].is_ascii_alphanumeric());
    if bytes[at] != b'r' || (ident_before && !byte_prefix) {
        return None;
    }

    let hashes = bytes[at + 1..].iter().take_while(|&&byte| byte == b'#').count();

    (bytes.get(at + 1 + hashes) == Some(&b'"')).then_some(hashes + 2)
}

/// Bytes a `'` at the start of REST spans: a char literal (`'x'`, `'\n'`) whole, a lifetime 1.
fn char_len(rest: &[u8]) -> usize {
    let body = if rest.get(1) == Some(&b'\\') { 3 } else { 2 };
    let width = rest.get(body - 1).map_or(1, |&byte| utf8_width(byte));

    if rest.get(body - 1 + width) == Some(&b'\'') {
        body + width
    } else {
        1
    }
}

fn utf8_width(first: u8) -> usize {
    match first {
        0xF0.. => 4,
        0xE0.. => 3,
        0xC0.. => 2,
        _ => 1,
    }
}

fn find(bytes: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    bytes[from..]
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|found| from + found)
}

#[cfg(test)]
#[path = "density_mask_tests.rs"]
mod tests;
