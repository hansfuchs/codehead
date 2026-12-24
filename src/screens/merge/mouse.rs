use super::{
    Act, Instant, KeyCode, KeyEvent, KeyModifiers, Menu, Merge, MouseButton, MouseEvent, MouseEventKind, Position,
    Stop, Sub,
};

impl Merge {
    pub(crate) fn mouse(&mut self, event: MouseEvent) -> Act {
        dispatch_mouse(self, event)
    }

    /// A click off the view: its open dropdown closes.
    pub(crate) fn close_menus(&mut self) {
        if let Some(tab) = self.tab() {
            tab.input.menu = None;
        }
    }
}

/// A click off an open input: as esc, never drops typed text unasked. False: the text is not saved.
fn leave_input(merge: &mut Merge) -> bool {
    if merge.unsaved() {
        return false;
    }

    if let Some(tab) = merge.tab() {
        tab.input.edit = None;
    }

    true
}

fn dispatch_mouse(merge: &mut Merge, event: MouseEvent) -> Act {
    merge.active = Instant::now();
    let at = Position {
        x: event.column,
        y: event.row,
    };
    let click = matches!(event.kind, MouseEventKind::Down(MouseButton::Left));
    let down = matches!(event.kind, MouseEventKind::Down(_));
    if down && !merge.layout.edit_rect.contains(at) && !leave_input(merge) {
        return Act::Toast("ctrl+enter: save the text · esc twice: drop it".into());
    }

    if click && let Some(action) = click_views(merge, at) {
        return action;
    }

    if merge.tab_ref().is_some_and(|tab| tab.sub == Sub::Changes) && merge.layout.body_area.contains(at) {
        if click && let Some(tab) = merge.tab() {
            tab.focus = None;
        }

        let Some(view) = merge.changes_view() else {
            return Act::None;
        };

        return match view.mouse(event) {
            crate::features::changes::Act::Toast(toast) => Act::Toast(toast),
            crate::features::changes::Act::Open(file, line) => Act::Open(file, line),
            _ => Act::None,
        };
    }

    match event.kind {
        MouseEventKind::Down(MouseButton::Right) => {
            focus_stop(merge, at);
            return Act::None;
        }
        MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
            wheel(
                merge,
                at,
                if event.kind == MouseEventKind::ScrollDown {
                    3
                } else {
                    -3
                },
            );

            return Act::None;
        }
        _ => {}
    }

    if !click {
        return Act::None;
    }

    // an open dropdown: a click on a row picks it, elsewhere closes it
    if merge.tab_ref().is_some_and(|tab| tab.input.menu.is_some()) {
        return click_dropdown(merge, at);
    }

    if merge.layout.edit_rect.contains(at) {
        if let Some((_, textarea)) = merge.tab().and_then(|tab| tab.input.edit.as_mut()) {
            textarea.mouse(event);
        }

        return Act::None;
    }

    click_overview(merge, event, at)
}

/// 2 panes: the wheel scrolls the one under the pointer.
fn wheel(merge: &mut Merge, at: Position, rows: isize) {
    let right = merge.layout.right.contains(at);
    let Some(tab) = merge.tab() else { return };
    let scroll = if right { &mut tab.scroll_right } else { &mut tab.scroll };

    *scroll = scroll.saturating_add_signed(rows);
    tab.free = true;
}

fn click_overview(merge: &mut Merge, event: MouseEvent, at: Position) -> Act {
    let Some(&(_, stop)) = merge.layout.hits.iter().find(|(rect, _)| rect.contains(at)) else {
        return Act::None;
    };

    let target = merge.target_at(at);

    if let Some(tab) = merge.tab() {
        // a click: the view stays put
        tab.free = true;
        tab.focus = Some(stop);
    }

    if let Some(target) = target {
        return merge.click_target(target);
    }

    if event.modifiers.contains(KeyModifiers::CONTROL) || event.modifiers.contains(KeyModifiers::SUPER) {
        return merge.open_on_github(stop);
    }

    match stop {
        // a click on a label removes it, on the checks banner toggles them
        Stop::Label(_)
        | Stop::AddLabel
        | Stop::Status
        | Stop::Checks
        | Stop::Update
        | Stop::Merge
        | Stop::NewComment => merge.activate(stop),
        _ => Act::None,
    }
}

/// A right click on a stop: only the focus there, 0 action (the host's context menu acts on it).
fn focus_stop(merge: &mut Merge, at: Position) {
    let Some(&(_, stop)) = merge.layout.hits.iter().find(|(rect, _)| rect.contains(at)) else {
        return;
    };

    if let Some(tab) = merge.tab() {
        tab.free = true;
        tab.focus = Some(stop);
        tab.input.menu = None;
    }
}

fn click_dropdown(merge: &mut Merge, at: Position) -> Act {
    if let Some(&(_, i)) = merge.layout.menu_hits.iter().find(|(rect, _)| rect.contains(at)) {
        if let Some(tab) = merge.tab()
            && let Some(Menu::Status(cur, _) | Menu::Mine { cur, .. } | Menu::Labels { cur, .. }) =
                tab.input.menu.as_mut()
        {
            *cur = i;
        }

        return merge.menu_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    }

    if let Some(tab) = merge.tab() {
        tab.input.menu = None;
    }

    Act::None
}

fn click_views(merge: &mut Merge, at: Position) -> Option<Act> {
    if let Some(&(_, sub)) = merge.layout.sub_hits.iter().find(|(rect, _)| rect.contains(at)) {
        return Some(merge.set_sub(sub));
    }

    None
}
