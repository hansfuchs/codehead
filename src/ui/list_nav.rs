//! The cursor keys and the mouse wheel of every list and dropdown, in 1 place: each list
//! behaves the same. ↑↓: 1 row (wraps at the ends), pgup/pgdn: 1 page, home/end: the 1st / last
//! row, the wheel over the list: 1 row (0 wrap).

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};

/// Which keys a list takes. A list under a text input (the prompt's dropdowns) leaves home / end
/// to the input's cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Keys {
    All,
    /// ↑↓ pgup pgdn: home / end stay with the text input.
    UnderInput,
}

/// The cursor after KEY on a list of LEN rows at CURSOR (PAGE rows a page). None: KEY moves 0
/// list cursor (another key, a modifier, an empty list).
pub(crate) fn key(key: &KeyEvent, cursor: usize, len: usize, page: usize, keys: Keys) -> Option<usize> {
    if len == 0 || !(key.modifiers - KeyModifiers::SHIFT).is_empty() {
        return None;
    }

    let last = len - 1;
    let cursor = cursor.min(last);
    let page = page.max(1);

    match key.code {
        KeyCode::Up => Some(if cursor == 0 { last } else { cursor - 1 }),
        KeyCode::Down => Some(if cursor >= last { 0 } else { cursor + 1 }),
        KeyCode::PageUp => Some(cursor.saturating_sub(page)),
        KeyCode::PageDown => Some((cursor + page).min(last)),
        KeyCode::Home if keys == Keys::All => Some(0),
        KeyCode::End if keys == Keys::All => Some(last),
        _ => None,
    }
}

/// The cursor after the wheel EVENT over AREA on a list of LEN rows. None: 0 wheel over AREA.
pub(crate) fn wheel(event: MouseEvent, area: Rect, cursor: usize, len: usize) -> Option<usize> {
    if len == 0 || !area.contains(Position::new(event.column, event.row)) {
        return None;
    }

    match event.kind {
        MouseEventKind::ScrollUp => Some(cursor.min(len - 1).saturating_sub(1)),
        MouseEventKind::ScrollDown => Some((cursor + 1).min(len - 1)),
        _ => None,
    }
}

/// The wheel EVENT over AREA as the list's ↑ / ↓ key (a list whose keys do the rest). None: 0
/// wheel over AREA, or the list's end (the wheel never wraps).
pub(crate) fn wheel_key(event: MouseEvent, area: Rect, cursor: usize, len: usize) -> Option<KeyEvent> {
    let next = wheel(event, area, cursor, len)?;

    let code = match next.cmp(&cursor.min(len - 1)) {
        std::cmp::Ordering::Less => KeyCode::Up,
        std::cmp::Ordering::Greater => KeyCode::Down,
        std::cmp::Ordering::Equal => return None,
    };

    Some(KeyEvent::new(code, KeyModifiers::NONE))
}

/// The smallest area around ROWS (a list's drawn rows).
pub(crate) fn rows_area<T>(rows: &[(Rect, T)]) -> Rect {
    rows.iter().fold(
        Rect::default(),
        |area, (row, _)| {
            if area.is_empty() { *row } else { area.union(*row) }
        },
    )
}

/// A wheel EVENT over AREA at all (a list takes it, even at its end: 0 scroll behind it).
pub(crate) fn is_wheel(event: MouseEvent, area: Rect) -> bool {
    matches!(event.kind, MouseEventKind::ScrollUp | MouseEventKind::ScrollDown)
        && area.contains(Position::new(event.column, event.row))
}

#[cfg(test)]
#[path = "list_nav_tests.rs"]
mod tests;
