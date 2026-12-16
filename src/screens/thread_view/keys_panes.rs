use super::{KeyCode, KeyEvent, KeyModifiers, Pane, SPLIT_MIN, View};

impl View {
    /// alt+1-5 / F1-F5: the tab, from every region (a dialog or filter of the threads keeps them).
    pub(super) fn key_pane_switch(&mut self, key: KeyEvent) -> Option<bool> {
        let number = crate::features::code::tab_key(&key, Pane::ALL.len())?;

        if self.sidebar.keys
            && self
                .sidebar
                .list
                .as_ref()
                .is_some_and(crate::features::thread_list::ThreadList::modal)
        {
            return None;
        }

        self.go_to(Pane::ALL[number - 1]);

        Some(false)
    }

    pub(super) fn key_files_typing(&mut self, key: KeyEvent) -> Option<bool> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

        if self.panes.pane == Pane::Files
            && !self.panes.prompt_focus
            && self.panes.files.typing()
            && !(ctrl && key.code == KeyCode::Char('c'))
        {
            let action = self.panes.files.key(key);

            self.files_act(action);
            return Some(false);
        }

        None
    }

    pub(super) fn key_pane_focus(&mut self, key: KeyEvent) -> Option<bool> {
        // the code tab: its editor takes its keys first (key_editor)
        if matches!(self.panes.pane, Pane::Code | Pane::Chat) || self.panes.prompt_focus {
            return None;
        }

        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

        if self.panes.pane == Pane::Changes
            && self.checkout_state.repo_focus
            && !(ctrl && key.code == KeyCode::Char('c'))
        {
            key_repo(self, key);
            return Some(false);
        }

        let esc_here = key.code == KeyCode::Esc
            && ((self.panes.pane == Pane::Changes && self.panes.changes.takes_esc())
                || (self.panes.pane == Pane::Merge && self.merge_state.merge.takes_esc()));
        if (key.code == KeyCode::Esc && !esc_here) || (ctrl && key.code == KeyCode::Char('c')) {
            return None;
        }

        key_focused_pane(self, key);

        Some(false)
    }
}

fn checkout_step(key: KeyEvent) -> isize {
    if matches!(key.code, KeyCode::Right | KeyCode::Char('l')) {
        1
    } else {
        -1
    }
}

impl View {
    /// The chat right of the changes view on / off (`ctrl+.` row of the changes view).
    pub(super) fn toggle_split(&mut self) {
        self.layout.split = !self.layout.split;
        self.stream.dirty = true;

        let columns = self.layout.columns;

        if self.layout.split && columns < SPLIT_MIN {
            self.toast(format!(
                "the chat on the right needs {SPLIT_MIN} columns, here: {columns}"
            ));
        } else if self.layout.split {
            self.toast("changes: the chat on the right");
        } else {
            self.toast("changes: full width");
        }
    }
}

/// The repo tabs: ←→ a repo, ↓ the branch tabs (shown) or the changes. The branch tabs: ←→ a
/// branch, ↑ the repo tabs, ↓ the changes. Enter / esc: the changes.
fn key_repo(view: &mut View, key: KeyEvent) {
    let modified = key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
    let branches = view.checkout_state.branch_focus;

    match key.code {
        KeyCode::Left | KeyCode::Right | KeyCode::Char('h' | 'l') if !modified && branches => {
            view.step_branch(checkout_step(key));
        }
        KeyCode::Left | KeyCode::Right | KeyCode::Char('h' | 'l') if !modified => {
            view.step_checkout(checkout_step(key));
        }
        KeyCode::Up if branches => view.checkout_state.branch_focus = false,
        KeyCode::Down if !branches && view.checkout_state.branch_pick() => view.checkout_state.branch_focus = true,
        KeyCode::Down | KeyCode::Enter | KeyCode::Esc => {
            view.checkout_state.repo_focus = false;
            view.checkout_state.branch_focus = false;
        }
        _ => {}
    }

    view.stream.dirty = true;
}

fn key_focused_pane(view: &mut View, key: KeyEvent) {
    if view.panes.pane == Pane::Merge {
        let action = view.merge_state.merge.key(key);

        view.merge_act(action);
        return;
    }

    if view.panes.pane == Pane::Changes
        && key.code == KeyCode::Up
        && key.modifiers.is_empty()
        && view.checkout_state.checkouts.len() > 1
        && view.panes.changes.at_top()
    {
        view.checkout_state.repo_focus = true;
        view.checkout_state.branch_focus = view.checkout_state.branch_pick();
        view.stream.dirty = true;
        return;
    }

    if view.panes.pane == Pane::Files {
        let action = view.panes.files.key(key);

        view.files_act(action);
    } else {
        let action = view.panes.changes.key(key);

        view.changes_act(action);
    }
}
