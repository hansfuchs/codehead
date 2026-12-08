//! The keys of every sidebar list, in 1 place: each sidebar walks as the changes sidebar does.
//! ↑ / k: 1 row up, ↓ / j: 1 row down (0 wrap: past an end, the sidebar's owner decides),
//! home / g / pgup: the 1st row, end / G / pgdn: the last row, [ / ]: the previous / next
//! section, ← fold, → open.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// What a key does to a sidebar's cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Move {
    /// The cursor to this row.
    Row(usize),
    /// Up past the 1st row (true) or down past the last row (false).
    Past(bool),
    /// The previous (false) or next (true) section.
    Section(bool),
    Fold,
    Open,
}

/// Which keys a sidebar takes. A sidebar with a filter input takes typed letters into the filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Letters {
    /// j k g G [ ] move the cursor.
    On,
    /// Arrows, page keys, home and end only.
    Off,
}

/// The move of KEY on a sidebar of LEN rows at CURSOR. None: KEY moves 0 cursor.
pub(crate) fn key(key: &KeyEvent, cursor: usize, len: usize, letters: Letters) -> Option<Move> {
    if !(key.modifiers - KeyModifiers::SHIFT).is_empty() {
        return None;
    }

    let last = len.saturating_sub(1);
    let first = cursor == 0 || len == 0;

    let step = match key.code {
        KeyCode::Up | KeyCode::PageUp if first => Move::Past(true),
        KeyCode::Down if cursor >= last => Move::Past(false),
        KeyCode::Up => Move::Row(cursor - 1),
        KeyCode::Down => Move::Row(cursor + 1),
        KeyCode::Home | KeyCode::PageUp => Move::Row(0),
        KeyCode::End | KeyCode::PageDown => Move::Row(last),
        KeyCode::Left => Move::Fold,
        KeyCode::Right => Move::Open,
        _ => return letter_key(key.code, letters, (cursor, first), last),
    };

    Some(step)
}

fn letter_key(code: KeyCode, letters: Letters, (cursor, first): (usize, bool), last: usize) -> Option<Move> {
    if letters == Letters::Off {
        return None;
    }

    let step = match code {
        KeyCode::Char('k') if first => Move::Past(true),
        KeyCode::Char('k') => Move::Row(cursor - 1),
        KeyCode::Char('j') if cursor >= last => Move::Past(false),
        KeyCode::Char('j') => Move::Row(cursor + 1),
        KeyCode::Char('g') => Move::Row(0),
        KeyCode::Char('G') => Move::Row(last),
        KeyCode::Char('[') => Move::Section(false),
        KeyCode::Char(']') => Move::Section(true),
        _ => return None,
    };

    Some(step)
}

#[cfg(test)]
#[path = "sidebar_nav_tests.rs"]
mod tests;
