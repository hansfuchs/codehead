use super::{MouseButton, MouseEvent, MouseEventKind, Position, View};
impl View {
    pub(super) fn mouse(&mut self, event: MouseEvent) {
        let at = Position::new(event.column, event.row);
        let click = matches!(event.kind, MouseEventKind::Down(MouseButton::Left));

        if self.mouse_editor_drag(event) {
            return;
        }

        if self.mouse_code(event) {
            return;
        }

        if matches!(event.kind, MouseEventKind::Down(_)) && !self.layout.view_rect.contains(at) {
            self.panes.changes.close_menus();
            self.merge_state.merge.detail.close_menus();
        }

        let panel = self.notes_panel.is_some() || self.access_panel.is_some();
        if !panel && self.mouse_threads_overlay(event) {
            return;
        }

        if self.mouse_context(event) {
            return;
        }

        if self.mouse_overlays(event) || self.mouse_cost_box(event, at, click) || self.mouse_checks(at, click) {
            return;
        }

        if self.mouse_activity(event) {
            return;
        }

        if click && !self.layout.input_rect.contains(at) {
            self.close_prompt_dropdowns();
        }

        // a click gives the keys back
        if click {
            self.stream.cursor = None;
        }

        self.selection.hover = Some(at);

        if self.mouse_agents(event, at, click) || self.mouse_navigation(at, click) {
            return;
        }

        if self.side_view() && self.mouse_act(event, at, click).is_break() {
            return;
        }

        self.mouse_stream(event, at);
    }
}

impl View {
    /// A click off the prompt's dropdowns closes them, as with esc (the command menu: 1 esc per level, max. 8).
    pub(super) fn close_prompt_dropdowns(&mut self) {
        let esc = super::KeyEvent::new(super::KeyCode::Esc, super::KeyModifiers::NONE);

        self.prompt.hist.close();

        let mut rounds = 0;

        while rounds < 8 && self.prompt_dropdown() {
            self.key_prompt_dropdown(esc);
            rounds += 1;
        }
    }

    /// The tokens box: a click toggles compact ↔ expanded; the wheel scrolls the expanded box.
    fn mouse_cost_box(&mut self, event: MouseEvent, at: Position, click: bool) -> bool {
        if !self.cost_box.rect.contains(at) {
            return false;
        }

        match event.kind {
            _ if click => self.cost_box.toggle(),
            MouseEventKind::ScrollDown if self.cost_box.expanded => {
                self.cost_box.scroll = self.cost_box.scroll.saturating_add(1);
            }
            MouseEventKind::ScrollUp if self.cost_box.expanded => {
                self.cost_box.scroll = self.cost_box.scroll.saturating_sub(1);
            }
            _ => return self.cost_box.expanded,
        }

        true
    }
}
