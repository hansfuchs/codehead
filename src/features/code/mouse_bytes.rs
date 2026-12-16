//! A mouse event over the editor as the bytes a terminal sends its program: SGR reports
//! (`CSI < b;x;y M/m`) once the program turned mouse reporting on; the wheel as arrow keys on
//! its alternate screen (alternate scroll) when it did not.

use alacritty_terminal::term::TermMode;
use ratatui::crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

/// The wheel moves this many lines per notch as arrow keys (alternate scroll), as xterm does.
const SCROLL_LINES: usize = 3;

/// EVENT at (COLUMN, ROW) of the editor, 0-based, for a program in MODE; None: 0 bytes.
// shortcut: SGR reports only (every editor turns them on), 0 X10 / UTF-8 mouse; add them for an old TUI.
pub(crate) fn mouse_bytes(event: MouseEvent, column: u16, row: u16, mode: TermMode) -> Option<Vec<u8>> {
    let reports = mode.intersects(TermMode::MOUSE_MODE);
    if !reports {
        return alternate_scroll(event.kind, mode);
    }

    if !mode.contains(TermMode::SGR_MOUSE) {
        return None;
    }

    let (button, press) = match event.kind {
        MouseEventKind::Down(button) => (button_code(button), true),
        MouseEventKind::Up(button) => (button_code(button), false),
        MouseEventKind::Drag(button) if mode.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION) => {
            (button_code(button) + 32, true)
        }
        MouseEventKind::Moved if mode.contains(TermMode::MOUSE_MOTION) => (35, true),
        MouseEventKind::ScrollUp => (64, true),
        MouseEventKind::ScrollDown => (65, true),
        MouseEventKind::ScrollLeft => (66, true),
        MouseEventKind::ScrollRight => (67, true),
        _ => return None,
    };

    let code = button + modifier_bits(event.modifiers);
    let end = if press { 'M' } else { 'm' };

    Some(format!("\x1b[<{code};{};{}{end}", column + 1, row + 1).into_bytes())
}

fn button_code(button: MouseButton) -> u8 {
    match button {
        MouseButton::Left => 0,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
    }
}

fn modifier_bits(modifiers: KeyModifiers) -> u8 {
    [
        (KeyModifiers::SHIFT, 4),
        (KeyModifiers::ALT, 8),
        (KeyModifiers::CONTROL, 16),
    ]
    .iter()
    .filter(|(modifier, _)| modifiers.contains(*modifier))
    .map(|(_, bit)| bit)
    .sum()
}

/// The wheel on the alternate screen of a program without mouse reports: arrow keys.
fn alternate_scroll(kind: MouseEventKind, mode: TermMode) -> Option<Vec<u8>> {
    if !mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
        return None;
    }

    let letter = match kind {
        MouseEventKind::ScrollUp => 'A',
        MouseEventKind::ScrollDown => 'B',
        _ => return None,
    };

    let prefix = if mode.contains(TermMode::APP_CURSOR) {
        "\x1bO"
    } else {
        "\x1b["
    };

    Some(format!("{prefix}{letter}").repeat(SCROLL_LINES).into_bytes())
}

#[cfg(test)]
#[path = "code_mouse_bytes_tests.rs"]
mod tests;
