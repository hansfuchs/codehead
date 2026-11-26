use super::*;

fn press(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn scroll(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    }
}

/// ↑↓ wrap, pages stop at the ends, home / end: the ends; under an input: 0 home / end.
#[test]
fn the_keys_move_the_cursor_the_same_way_in_every_list() {
    let moved = |code, cursor, keys| key(&press(code), cursor, 25, 10, keys);

    assert_eq!(moved(KeyCode::Up, 0, Keys::All), Some(24));
    assert_eq!(moved(KeyCode::Down, 24, Keys::All), Some(0));
    assert_eq!(moved(KeyCode::PageDown, 20, Keys::All), Some(24));
    assert_eq!(moved(KeyCode::PageUp, 5, Keys::All), Some(0));
    assert_eq!(moved(KeyCode::End, 3, Keys::All), Some(24));
    assert_eq!(moved(KeyCode::Home, 9, Keys::All), Some(0));
    assert_eq!(moved(KeyCode::Home, 9, Keys::UnderInput), None);
    assert_eq!(moved(KeyCode::Char('j'), 9, Keys::All), None);
    assert_eq!(
        key(&KeyEvent::new(KeyCode::Up, KeyModifiers::CONTROL), 3, 25, 10, Keys::All),
        None
    );
    assert_eq!(key(&press(KeyCode::Up), 0, 0, 10, Keys::All), None);
}

/// The wheel over the list: 1 row, 0 wrap; outside of it: 0.
#[test]
fn the_wheel_over_the_list_moves_1_row() {
    let area = Rect::new(2, 2, 10, 5);

    assert_eq!(wheel(scroll(MouseEventKind::ScrollDown, 3, 3), area, 4, 5), Some(4));
    assert_eq!(wheel(scroll(MouseEventKind::ScrollDown, 3, 3), area, 1, 5), Some(2));
    assert_eq!(wheel(scroll(MouseEventKind::ScrollUp, 3, 3), area, 0, 5), Some(0));
    assert_eq!(wheel(scroll(MouseEventKind::ScrollUp, 30, 3), area, 3, 5), None);
    assert!(is_wheel(scroll(MouseEventKind::ScrollUp, 3, 3), area));
}
