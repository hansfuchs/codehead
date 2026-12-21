use super::{MouseEvent, Position, Region, View};

impl View {
    /// A right click: the thing under it takes the focus (0 action of its own), then its context
    /// menu opens, as ctrl+. there. An open context menu: a right click out of it opens the one of
    /// the thing there. True: the click is done.
    pub(super) fn mouse_context(&mut self, event: MouseEvent) -> bool {
        if !crate::ui::context_menu::is_click(event) {
            return false;
        }

        let keep = self
            .ctx
            .as_mut()
            .is_some_and(|menu| !matches!(menu.mouse(event), crate::ui::context_menu::Out::Close));
        if keep {
            return true;
        }

        self.ctx = None;

        if self.access_panel.is_some()
            || self.notes_panel.is_some()
            || self.menu.is_some()
            || self.ide.ide_pick.is_some()
        {
            return true;
        }

        let at = Position::new(event.column, event.row);

        self.stream.dirty = true;

        if context_target(self, event, at) {
            self.open_ctx();
        }

        true
    }
}

/// The focus to the thing at AT: an agent's card, a row of the view, the chat or the prompt.
/// False: 0 thing with a context menu there.
fn context_target(view: &mut View, event: MouseEvent, at: Position) -> bool {
    let card = view
        .agents
        .cards
        .borrow()
        .iter()
        .find(|(_, rect)| rect.contains(at))
        .map(|(agent, _)| agent.clone());

    if let Some(agent) = card {
        view.set_region(Region::Prompt);
        view.focus_agents(Some(&agent));
        return view.agents.agents_focus.is_some();
    }

    if view.side_view() && view.layout.view_rect.contains(at) {
        view.set_region(Region::View);
        return view.mouse_act(event, at, true).is_break();
    }

    if let Some(row) = view.row_at(at.y).filter(|_| view.layout.stream_rect.contains(at)) {
        view.set_region(Region::Prompt);
        view.focus_section_at(row);
        return true;
    }

    let prompt = view.layout.input_rect.contains(at) || view.prompt.input.area().contains(at);

    if prompt || view.layout.stream_rect.contains(at) {
        view.set_region(Region::Prompt);
        return true;
    }

    false
}
