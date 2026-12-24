use super::{Act, MouseButton, MouseEvent, MouseEventKind, View};

impl View {
    /// A click on a row only moves the cursor there; the right button's context menu is the host's.
    pub(crate) fn mouse(&mut self, event: MouseEvent) -> Act {
        mouse_view(self, event)
    }

    /// A click off the view: its open dropdown (the commit picker) closes.
    pub(crate) fn close_menus(&mut self) {
        self.scm.pick = None;
    }
}

fn click_row(event: MouseEvent, last: usize, view: &mut View) {
    view.filter_state.filtering = false;
    view.scm.focus = false;
    view.at = view
        .row_at_y(event.row)
        .unwrap_or(view.top + usize::from(event.row - view.layout.area.y))
        .min(last);
}

fn scroll_mouse_down(last: usize, view: &mut View) {
    view.top = (view.top + 3).min(
        view.layout
            .rows
            .len()
            .saturating_sub(usize::from(view.layout.area.height)),
    );
    view.at = view.at.max(view.top + 1).min(last);
}

fn mouse_view(view: &mut View, event: MouseEvent) -> Act {
    if view.modal_state.modal.is_some() {
        return view.modal_mouse(event);
    }

    // the shown commit's modal covers the panel too
    if let Some(peek) = view.peek.as_mut().filter(|peek| peek.modal_state.modal.is_some()) {
        return peek.mouse(event);
    }

    let at = ratatui::layout::Position {
        x: event.column,
        y: event.row,
    };
    if view.scm.rect.contains(at) || view.scm.picking() {
        return view.panel_mouse(event);
    }

    // the panel's commit in the review's place: the review's mouse is its
    if let Some(peek) = view.peek.as_mut() {
        if matches!(event.kind, MouseEventKind::Down(_)) {
            view.scm.focus = false;
        }

        return peek.mouse(event);
    }

    let click = matches!(event.kind, MouseEventKind::Down(MouseButton::Left));

    // the filter input: its own mouse (cursor, selection + copy); a click on the row opens it
    if view.filter_state.filtering && view.filter_state.filter_ta.mouse(event) {
        view.filter_state.filter_ta.copied = None;
        return Act::None;
    }

    if click && view.layout.filter_rect.contains(at) {
        view.filter_state.filtering = true;
        view.scm.focus = false;
        view.filter_state.filter_ta.move_end();
        view.filter_state.filter_ta.mouse(event);
        return Act::None;
    }

    if !view.layout.area.contains(at) {
        return Act::None;
    }

    let last = view.layout.rows.len().saturating_sub(1);

    match event.kind {
        MouseEventKind::ScrollDown => scroll_mouse_down(last, view),
        MouseEventKind::ScrollUp => {
            view.top = view.top.saturating_sub(3);
            view.at = view
                .at
                .min(view.top + usize::from(view.layout.area.height).saturating_sub(2));
        }
        MouseEventKind::Down(MouseButton::Left | MouseButton::Right) => click_row(event, last, view),
        _ => {}
    }

    Act::None
}
