use super::{Act, Focus, Mode, MouseButton, MouseEvent, MouseEventKind, Out, Position, StatusTab, ThreadList};

impl ThreadList {
    pub(crate) fn mouse(&mut self, event: MouseEvent) -> Out {
        mouse_thread_list(self, event)
    }

    /// A click at AT is the edit form's (it covers the screen) or the open actions dropdown's:
    /// true. Else the dropdown closes (a click off it).
    pub(crate) fn takes_click(&mut self, at: Position) -> bool {
        if self.editing() {
            return true;
        }

        let hit =
            self.job_state.actions.is_some() && self.hit_regions.act_rows.iter().any(|(rect, _)| rect.contains(at));

        if !hit {
            self.job_state.actions = None;
        }

        hit
    }
}

fn mouse_thread_list(state: &mut ThreadList, event: MouseEvent) -> Out {
    state.poll(true);
    let at = Position {
        x: event.column,
        y: event.row,
    };

    if let Some(form) = state.form.as_mut() {
        if let Some(panel) = form.access_panel.as_mut() {
            let pick = panel.mouse(event);

            form.access_pick(pick);
        }

        return Out::None;
    }

    if state.filter.mouse(event) {
        state.filter.copied = None;

        if matches!(event.kind, MouseEventKind::Down(_)) {
            state.filtering = state.mode == Mode::Manage;
            state.focus = Focus::List;
        }

        return Out::None;
    }

    match event.kind {
        MouseEventKind::Down(MouseButton::Left) => click_thread_list(state, at),
        MouseEventKind::Down(MouseButton::Right) => context_click(state, at),
        MouseEventKind::ScrollDown if state.view.cards() && state.list.contains(at) => {
            state.cursor = (state.cursor + 1).min(state.visible().len().saturating_sub(1));
            Out::None
        }
        MouseEventKind::ScrollUp if state.view.cards() && state.list.contains(at) => {
            state.cursor = state.cursor.saturating_sub(1);
            Out::None
        }
        _ => Out::Pass,
    }
}

fn click_thread_list(state: &mut ThreadList, at: Position) -> Out {
    if let Some(&(_, act)) = state.hit_regions.act_rows.iter().find(|(rect, _)| rect.contains(at)) {
        return state.run(act);
    }

    state.job_state.actions = None;
    state.job_state.pending = None;
    state.filtering = false;

    if state.repos.click(at) {
        state.focus = Focus::Repos;
        state.repo_pick = state.repo_tabs().get(state.repos.i).cloned();
        state.cursor = 0;
        state.offset = 0;
        return Out::None;
    }

    if state.views.click(at) {
        state.focus = Focus::Views;
        let all = state.views_all();

        state.set_view(all[state.views.i.min(all.len() - 1)]);
        return Out::None;
    }

    if state.has_spaces() && state.hit_regions.spaces.click(at) {
        state.focus = Focus::Space;
        state.cursor = 0;
        state.offset = 0;
        return Out::None;
    }

    if state.has_stats() && state.stats.click(at) {
        state.focus = Focus::Status;
        state.stat_pick = StatusTab::ALL.get(state.stats.i).copied();
        state.cursor = 0;
        state.offset = 0;
        return Out::None;
    }

    let Some(&(_, row)) = state.hit_regions.rows.iter().find(|(rect, _)| rect.contains(at)) else {
        return Out::Pass;
    };

    state.focus = Focus::List;

    // the menu: a click opens; the start screen: a click picks, a 2nd opens
    if state.mode == Mode::Switch || row == state.cursor {
        state.cursor = row;
        return state.run(Act::Open);
    }

    state.cursor = row;

    Out::None
}

/// A right click on a card: the cursor there, its actions open (as ctrl+.); elsewhere: 0.
fn context_click(state: &mut ThreadList, at: Position) -> Out {
    state.job_state.pending = None;

    let Some(&(_, row)) = state.hit_regions.rows.iter().find(|(rect, _)| rect.contains(at)) else {
        state.job_state.actions = None;
        return Out::None;
    };

    state.focus = Focus::List;
    state.cursor = row;
    state.job_state.actions = (!state.acts().is_empty()).then_some(0);

    Out::None
}
