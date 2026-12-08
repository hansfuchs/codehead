use super::*;

fn press(code: KeyCode, cursor: usize, len: usize, letters: Letters) -> Option<Move> {
    key(&KeyEvent::new(code, KeyModifiers::NONE), cursor, len, letters)
}

#[test]
fn the_arrows_step_1_row_and_stop_past_the_ends() {
    assert_eq!(press(KeyCode::Down, 0, 3, Letters::Off), Some(Move::Row(1)));
    assert_eq!(press(KeyCode::Up, 2, 3, Letters::Off), Some(Move::Row(1)));
    assert_eq!(press(KeyCode::Up, 0, 3, Letters::Off), Some(Move::Past(true)));
    assert_eq!(press(KeyCode::Down, 2, 3, Letters::Off), Some(Move::Past(false)));
}

#[test]
fn the_page_keys_jump_to_the_ends() {
    assert_eq!(press(KeyCode::PageUp, 2, 5, Letters::Off), Some(Move::Row(0)));
    assert_eq!(press(KeyCode::PageUp, 0, 5, Letters::Off), Some(Move::Past(true)));
    assert_eq!(press(KeyCode::PageDown, 1, 5, Letters::Off), Some(Move::Row(4)));
    assert_eq!(press(KeyCode::End, 1, 5, Letters::Off), Some(Move::Row(4)));
}

#[test]
fn letters_move_only_a_sidebar_without_a_filter() {
    assert_eq!(press(KeyCode::Char('j'), 0, 3, Letters::On), Some(Move::Row(1)));
    assert_eq!(press(KeyCode::Char('G'), 0, 3, Letters::On), Some(Move::Row(2)));
    assert_eq!(press(KeyCode::Char(']'), 0, 3, Letters::On), Some(Move::Section(true)));
    assert_eq!(press(KeyCode::Char('j'), 0, 3, Letters::Off), None);
}

#[test]
fn a_ctrl_key_moves_0_cursor() {
    let ctrl = KeyEvent::new(KeyCode::Down, KeyModifiers::CONTROL);

    let step = key(&ctrl, 0, 3, Letters::On);

    assert_eq!(step, None);
}
