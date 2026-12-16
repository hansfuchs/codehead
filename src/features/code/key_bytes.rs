//! A key of codehead's terminal as the bytes a terminal sends its program. Legacy bytes, as
//! xterm sends them; once the program asks for the kitty protocol (`DISAMBIGUATE_ESC_CODES`), the
//! keys legacy can't tell apart (esc, ctrl / alt + a key, a modified enter / tab / backspace) as
//! `CSI code ; modifiers u`.

use alacritty_terminal::term::TermMode;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// KEY as bytes for a program in MODE; None: a key with 0 bytes (a lone modifier, media keys).
pub(crate) fn key_bytes(key: KeyEvent, mode: TermMode) -> Option<Vec<u8>> {
    let modifiers = key.modifiers;
    let kitty = mode.contains(TermMode::DISAMBIGUATE_ESC_CODES);
    if kitty && let Some(code) = kitty_code(key) {
        return Some(csi_u(code, modifiers));
    }

    match key.code {
        KeyCode::Char(typed) => Some(char_bytes(typed, modifiers)),
        KeyCode::Enter => Some(alt_prefixed(b"\r", modifiers)),
        KeyCode::Tab => Some(b"\t".to_vec()),
        KeyCode::BackTab => Some(b"\x1b[Z".to_vec()),
        KeyCode::Backspace if modifiers.contains(KeyModifiers::CONTROL) => Some(vec![0x08]),
        KeyCode::Backspace => Some(alt_prefixed(b"\x7f", modifiers)),
        KeyCode::Esc => Some(b"\x1b".to_vec()),
        _ => special_bytes(key.code, modifiers, mode.contains(TermMode::APP_CURSOR)),
    }
}

/// The kitty code of a key legacy bytes can't tell apart; None: legacy bytes say it.
fn kitty_code(key: KeyEvent) -> Option<u32> {
    let modifiers = key.modifiers;
    let chord = modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER);
    let any = chord || modifiers.contains(KeyModifiers::SHIFT);

    match key.code {
        KeyCode::Esc => Some(27),
        KeyCode::Enter if any => Some(13),
        KeyCode::Tab if any => Some(9),
        KeyCode::Backspace if any => Some(127),
        // the unshifted key: ctrl+shift+a is `97;6u`, as kitty sends it
        KeyCode::Char(typed) if chord => typed.to_lowercase().next().map(u32::from),
        _ => None,
    }
}

fn csi_u(code: u32, modifiers: KeyModifiers) -> Vec<u8> {
    match modifier_param(modifiers) {
        1 => format!("\x1b[{code}u"),
        param => format!("\x1b[{code};{param}u"),
    }
    .into_bytes()
}

/// The xterm modifier parameter: 1 + shift 1, alt 2, ctrl 4, super 8.
fn modifier_param(modifiers: KeyModifiers) -> u8 {
    [
        (KeyModifiers::SHIFT, 1),
        (KeyModifiers::ALT, 2),
        (KeyModifiers::CONTROL, 4),
        (KeyModifiers::SUPER, 8),
    ]
    .iter()
    .filter(|(modifier, _)| modifiers.contains(*modifier))
    .fold(1, |param, (_, bit)| param + bit)
}

fn alt_prefixed(bytes: &[u8], modifiers: KeyModifiers) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() + 1);

    if modifiers.contains(KeyModifiers::ALT) {
        out.push(0x1b);
    }

    out.extend_from_slice(bytes);
    out
}

/// A typed char: ctrl folds it into a control byte (ctrl+a 0x01, ctrl+space 0x00, ctrl+/ 0x1f),
/// alt puts esc in front.
fn char_bytes(typed: char, modifiers: KeyModifiers) -> Vec<u8> {
    let control = modifiers
        .contains(KeyModifiers::CONTROL)
        .then(|| control_byte(typed))
        .flatten();

    match control {
        Some(byte) => alt_prefixed(&[byte], modifiers),
        None => alt_prefixed(typed.to_string().as_bytes(), modifiers),
    }
}

fn control_byte(typed: char) -> Option<u8> {
    match typed.to_ascii_lowercase() {
        letter @ 'a'..='z' => Some(letter as u8 & 0x1f),
        ' ' | '@' | '2' => Some(0x00),
        '[' | '3' => Some(0x1b),
        '\\' | '4' => Some(0x1c),
        ']' | '5' => Some(0x1d),
        '^' | '6' => Some(0x1e),
        '_' | '/' | '7' => Some(0x1f),
        '?' | '8' => Some(0x7f),
        _ => None,
    }
}

/// Arrows, home / end, page keys, insert / delete, F1-F12: `CSI 1;m X` / `CSI n;m ~` with
/// modifiers; without: `CSI X` (app cursor mode: `SS3 X`), `SS3 P-S`, `CSI n ~`.
fn special_bytes(code: KeyCode, modifiers: KeyModifiers, app_cursor: bool) -> Option<Vec<u8>> {
    let param = modifier_param(modifiers);

    let text = match (letter_key(code), tilde_key(code)) {
        (Some((letter, _)), _) if param > 1 => format!("\x1b[1;{param}{letter}"),
        (Some((letter, ss3)), _) if ss3 || app_cursor => format!("\x1bO{letter}"),
        (Some((letter, _)), _) => format!("\x1b[{letter}"),
        (None, Some(number)) if param > 1 => format!("\x1b[{number};{param}~"),
        (None, Some(number)) => format!("\x1b[{number}~"),
        (None, None) => return None,
    };

    Some(text.into_bytes())
}

/// Keys ending in a letter: (the letter, sent as `SS3 X` unmodified: F1-F4).
fn letter_key(code: KeyCode) -> Option<(char, bool)> {
    Some(match code {
        KeyCode::Up => ('A', false),
        KeyCode::Down => ('B', false),
        KeyCode::Right => ('C', false),
        KeyCode::Left => ('D', false),
        KeyCode::Home => ('H', false),
        KeyCode::End => ('F', false),
        KeyCode::F(1) => ('P', true),
        KeyCode::F(2) => ('Q', true),
        KeyCode::F(3) => ('R', true),
        KeyCode::F(4) => ('S', true),
        _ => return None,
    })
}

fn tilde_key(code: KeyCode) -> Option<u8> {
    Some(match code {
        KeyCode::Insert => 2,
        KeyCode::Delete => 3,
        KeyCode::PageUp => 5,
        KeyCode::PageDown => 6,
        KeyCode::F(5) => 15,
        KeyCode::F(6) => 17,
        KeyCode::F(7) => 18,
        KeyCode::F(8) => 19,
        KeyCode::F(9) => 20,
        KeyCode::F(10) => 21,
        KeyCode::F(11) => 23,
        KeyCode::F(12) => 24,
        _ => return None,
    })
}

#[cfg(test)]
#[path = "code_key_bytes_tests.rs"]
mod tests;
