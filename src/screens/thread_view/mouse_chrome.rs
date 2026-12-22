use super::{KeyModifiers, MouseEvent, Pane, Position, Region, View, open_url};
use std::ops::ControlFlow;
impl View {
    pub(super) fn mouse_agents(&mut self, event: MouseEvent, at: Position, click: bool) -> bool {
        if click
            && event.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER)
            && let Some(url) = crate::ui::urls::at(&self.selection.last_frame, at)
        {
            crate::infra::browser::open_url(&url);
            self.toast(format!("open {url}"));
            return true;
        }

        // the worktree's URL (portless): the browser
        if click
            && let Some((rect, url)) = &self.urls_state.url_rect
            && rect.contains(at)
        {
            let url = url.clone();

            open_url(&url);
            self.toast(format!("open {url}"));
            return true;
        }

        // the sequence line of an agent card: its sequence box opens (open: closes)
        let sequence_at = self
            .agents
            .sequence_slots
            .borrow()
            .iter()
            .find(|(_, rect)| rect.contains(at))
            .map(|(agent, _)| agent.clone());

        if click && let Some(agent) = sequence_at {
            match self
                .sequence_bars
                .iter_mut()
                .find(|bar| bar.agent == agent && bar.is_open())
            {
                Some(bar) => bar.close(),
                None => self.open_sequence(&agent, false),
            }

            self.stream.dirty = true;
            return true;
        }

        click && self.mouse_agent_menu(at)
    }

    /// A click on the open agent menu or an agent's card. Out of both: the menu closes, false (the click goes on).
    fn mouse_agent_menu(&mut self, at: Position) -> bool {
        if self.click_agents_menu(at) {
            return true;
        }

        let card_at = self
            .agents
            .cards
            .borrow()
            .iter()
            .find(|(_, rect)| rect.contains(at))
            .map(|(agent, _)| agent.clone());

        if let Some(agent) = card_at {
            self.click_agent(&agent);
            return true;
        }

        if self.agents.agents_focus.take().is_some() {
            self.stream.dirty = true;
        }

        false
    }

    pub(super) fn mouse_navigation(&mut self, at: Position, click: bool) -> bool {
        if click && self.chain.rect.is_some_and(|rect| rect.contains(at)) {
            self.open_chain();
            return true;
        }

        if click && self.layout.badge_rect.contains(at) {
            self.open_notes_panel();
            return true;
        }

        if click && self.click_code_chip(at) {
            return true;
        }

        // the view bar
        if click && let Some(&(_, pane)) = self.layout.bar_rects.iter().find(|(rect, _)| rect.contains(at)) {
            self.go_to(pane);
            return true;
        }

        // a repo tab of the changes view
        if click && self.panes.pane == Pane::Changes && self.checkout_state.checkout_tabs.click(at) {
            self.pick_repo(self.checkout_state.checkout_tabs.i);
            self.checkout_state.repo_focus = self.checkout_state.checkouts.len() > 1;
            self.checkout_state.branch_focus = false;
            self.panes.prompt_focus = false;
            return true;
        }

        // a branch tab of the changes view
        if click && self.panes.pane == Pane::Changes && self.checkout_state.branch_tabs.click(at) {
            self.pick_branch(self.checkout_state.branch_tabs.i);
            self.checkout_state.repo_focus = true;
            self.checkout_state.branch_focus = true;
            self.panes.prompt_focus = false;
            return true;
        }

        false
    }

    pub(super) fn mouse_act(&mut self, event: MouseEvent, at: Position, click: bool) -> ControlFlow<()> {
        if self.layout.view_rect.contains(at) {
            self.panes.prompt_focus = self.panes.prompt_focus && !click;
            self.checkout_state.repo_focus = self.checkout_state.repo_focus && !click;
            self.checkout_state.branch_focus = self.checkout_state.branch_focus && !click;

            mouse_view(self, event, click);

            return ControlFlow::Break(());
        }

        // the chat of the split: as the chat view below (scroll, links, selection + copy)
        if click && self.layout.input_rect.contains(at) {
            self.set_region(Region::Prompt);
        }

        ControlFlow::Continue(())
    }
}

fn mouse_view(view: &mut View, event: MouseEvent, click: bool) {
    if view.panes.pane == Pane::Files {
        view.panes.files.mouse(event);
    } else if view.panes.pane == Pane::Code {
        // the chat beside the editor closes, with the question or the search that had the keys
        if click {
            view.set_region(Region::View);
        }

        view.mouse_editor(event);
    } else if view.panes.pane == Pane::Merge {
        let act = view.merge_state.merge.mouse(event);

        view.merge_act(act);
    } else {
        let act = view.panes.changes.mouse(event);

        view.changes_act(act);
    }
}
