use super::{KeyCode, KeyEvent, KeyModifiers, View};

impl View {
    pub(super) fn key_global(&mut self, key: KeyEvent) -> Option<bool> {
        if let Some(panel) = self.access_panel.as_mut() {
            let pick = panel.key(key);

            self.access_pick(pick);
            return Some(false);
        }

        // notifications (ctrl+n): over everything, the menu too
        if let Some(panel) = self.notes_panel.as_mut() {
            let pick = panel.key(key);

            return Some(self.notes_pick(pick));
        }

        if crate::features::notifications::is_key(&key) {
            self.menu = None;
            self.notes_panel = Some(crate::features::notifications::Panel::open(Some(&self.id)));
            self.stream.dirty = true;
            return Some(false);
        }

        if let Some(menu) = self.menu.as_mut() {
            let action = menu.key(key);

            return Some(self.menu_action(action));
        }

        // ctrl+p: the sidebar on / off, from every field, box and dropdown
        if crate::infra::config::sidebar_key().matches(&key) {
            self.toggle_sidebar();
            return Some(false);
        }

        // ctrl+i: the quick modal
        if crate::infra::config::quick_key().matches(&key) {
            self.open_menu();
            return Some(false);
        }

        // tab on the context menu: it closes, tab moves the focus on (key_focus)
        if matches!(key.code, KeyCode::Tab | KeyCode::BackTab) && self.ctx.take().is_some() {
            self.stream.dirty = true;
        }

        // the context menu (ctrl+.): its keys first
        if let Some(ctx) = self.ctx.as_mut() {
            let out = ctx.key(key);

            return Some(self.ctx_out(&out));
        }

        // the thread list has its own actions dropdown (right of the sidebar): ctrl+. goes there
        if crate::ui::context_menu::is_key(&key) && !self.sidebar.keys {
            self.open_ctx();
            return Some(false);
        }

        None
    }
    pub(super) fn key_focus(&mut self, key: KeyEvent) -> Option<bool> {
        let tab = matches!(key.code, KeyCode::Tab | KeyCode::BackTab)
            && !key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);

        // tab on a dropdown (the IDE's repo picker, the commit picker, a PR's menu): it closes,
        // the focus moves on
        if tab {
            self.ide.ide_pick = None;
            self.panes.changes.close_menus();
            self.merge_state.merge.detail.close_menus();
        }

        if tab && !self.tab_is_local() {
            return Some(cycle_focus(self, key));
        }

        if self.agents.agents_focus.is_some() {
            self.agents_key(key);
            self.stream.dirty = true;
            return Some(false);
        }

        // the IDE's repo picker: its keys first
        if self.ide.ide_pick.is_some() {
            self.ide_pick_key(key);
            self.stream.dirty = true;
            return Some(false);
        }

        None
    }
}

fn cycle_focus(view: &mut View, key: KeyEvent) -> bool {
    view.cycle(if key.code == KeyCode::Tab { 1 } else { -1 });
    false
}
