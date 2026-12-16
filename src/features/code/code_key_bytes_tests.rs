use super::*;

fn press(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
    KeyEvent::new(code, modifiers)
}

const CTRL: KeyModifiers = KeyModifiers::CONTROL;
const SHIFT: KeyModifiers = KeyModifiers::SHIFT;
const ALT: KeyModifiers = KeyModifiers::ALT;
const NONE: KeyModifiers = KeyModifiers::NONE;

fn kitty() -> TermMode {
    TermMode::DISAMBIGUATE_ESC_CODES
}

#[test]
fn legacy_keys_are_xterm_bytes() {
    let cases: [(KeyEvent, &[u8]); 16] = [
        (press(KeyCode::Char('x'), NONE), b"x"),
        (press(KeyCode::Char('X'), SHIFT), b"X"),
        (press(KeyCode::Char('ä'), NONE), "ä".as_bytes()),
        (press(KeyCode::Char('p'), CTRL), b"\x10"),
        (press(KeyCode::Char(' '), CTRL), b"\x00"),
        (press(KeyCode::Char('/'), CTRL), b"\x1f"),
        (press(KeyCode::Char('b'), ALT), b"\x1bb"),
        (press(KeyCode::Enter, NONE), b"\r"),
        (press(KeyCode::Tab, NONE), b"\t"),
        (press(KeyCode::BackTab, SHIFT), b"\x1b[Z"),
        (press(KeyCode::Backspace, NONE), b"\x7f"),
        (press(KeyCode::Esc, NONE), b"\x1b"),
        (press(KeyCode::Up, NONE), b"\x1b[A"),
        (press(KeyCode::Right, CTRL), b"\x1b[1;5C"),
        (press(KeyCode::F(1), NONE), b"\x1bOP"),
        (press(KeyCode::Delete, SHIFT), b"\x1b[3;2~"),
    ];

    for (key, want) in cases {
        let bytes = key_bytes(key, TermMode::empty());

        assert_eq!(bytes.as_deref(), Some(want), "{key:?}");
    }
}

#[test]
fn app_cursor_mode_sends_ss3_arrows() {
    let bytes = key_bytes(press(KeyCode::Up, NONE), TermMode::APP_CURSOR);

    assert_eq!(bytes.as_deref(), Some(&b"\x1bOA"[..]));
}

/// The owner's Flow binds (keys/flow.json) as a German layout delivers them through codehead's
/// terminal (kitty, `DISAMBIGUATE` only: the unshifted key + its modifiers).
#[test]
fn kitty_mode_tells_apart_what_legacy_folds() {
    let cases: [(KeyEvent, &str); 12] = [
        (press(KeyCode::Esc, NONE), "\x1b[27u"),
        (press(KeyCode::Char('p'), CTRL), "\x1b[112;5u"),
        (press(KeyCode::Char('Q'), CTRL | SHIFT), "\x1b[113;6u"),
        (press(KeyCode::Char('7'), CTRL | SHIFT), "\x1b[55;6u"),
        (press(KeyCode::Char('ä'), CTRL), "\x1b[228;5u"),
        (press(KeyCode::Char('ö'), CTRL), "\x1b[246;5u"),
        (press(KeyCode::Char('#'), CTRL), "\x1b[35;5u"),
        (press(KeyCode::Char('\\'), CTRL), "\x1b[92;5u"),
        (press(KeyCode::Char('+'), CTRL), "\x1b[43;5u"),
        (press(KeyCode::Char('='), CTRL), "\x1b[61;5u"),
        (press(KeyCode::Enter, SHIFT), "\x1b[13;2u"),
        (press(KeyCode::Left, CTRL | ALT), "\x1b[1;7D"),
    ];

    for (key, want) in cases {
        let bytes = key_bytes(key, kitty());

        assert_eq!(bytes.as_deref(), Some(want.as_bytes()), "{key:?}");
    }
}

#[test]
fn kitty_mode_keeps_plain_text_and_plain_enter() {
    let typed = key_bytes(press(KeyCode::Char('ß'), NONE), kitty());
    let enter = key_bytes(press(KeyCode::Enter, NONE), kitty());

    assert_eq!(typed.as_deref(), Some("ß".as_bytes()));
    assert_eq!(enter.as_deref(), Some(&b"\r"[..]));
}

#[test]
fn a_lone_modifier_has_no_bytes() {
    let modifier = press(
        KeyCode::Modifier(ratatui::crossterm::event::ModifierKeyCode::LeftShift),
        SHIFT,
    );

    assert_eq!(key_bytes(modifier, TermMode::empty()), None);
}
