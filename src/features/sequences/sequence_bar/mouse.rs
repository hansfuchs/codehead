use super::{Act, KeyCode, KeyEvent, Mode, MouseButton, MouseEvent, MouseEventKind, Position, SequenceBar};

impl SequenceBar {
    /// None: the event is not the bar's.
    pub(crate) fn mouse(&mut self, event: MouseEvent) -> Option<Act> {
        mouse_sequence_bar(self, event)
    }
}

/// A click on a row: its enter. A step of the running sequence: the 1st click picks it.
fn click_row(at: Position, bar: &mut SequenceBar) -> Act {
    let Some(&(_, i)) = bar.popup_state.rows.iter().find(|(area, _)| area.contains(at)) else {
        return Act::None;
    };

    let again = std::mem::replace(&mut bar.popup_state.cur, i) == i;
    if !again && matches!(bar.popup_state.mode, Mode::Steps) {
        return Act::None;
    }

    bar.key(KeyEvent::from(KeyCode::Enter)).unwrap_or(Act::None)
}

fn popup_mouse(event: MouseEvent, at: Position, bar: &mut SequenceBar) -> Act {
    match event.kind {
        MouseEventKind::ScrollDown => {
            bar.popup_state.cur = (bar.popup_state.cur + 1).min(bar.len().saturating_sub(1));
        }
        MouseEventKind::ScrollUp => bar.popup_state.cur = bar.popup_state.cur.saturating_sub(1),
        MouseEventKind::Down(MouseButton::Left) => return click_row(at, bar),
        _ => {}
    }

    Act::None
}

fn toggle_popup(bar: &mut SequenceBar) {
    if bar.popup_state.open {
        bar.popup_state.open = false;
    } else {
        bar.open();
    }
}

fn mouse_sequence_bar(state: &mut SequenceBar, event: MouseEvent) -> Option<Act> {
    let at = Position {
        x: event.column,
        y: event.row,
    };

    state.popup_state.hover = state.popup_state.bar.contains(at);

    if matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) && state.popup_state.bar.contains(at) {
        toggle_popup(state);
        return Some(Act::None);
    }

    if state.popup_state.open && state.popup_state.popup.contains(at) {
        return Some(popup_mouse(event, at, state));
    }

    None
}
