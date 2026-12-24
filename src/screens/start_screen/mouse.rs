use super::{
    App, KeyModifiers, Modal, MouseButton, MouseEvent, MouseEventKind, Position, Screen, Tab, mouse_agent_form,
    mouse_compose, mouse_lists,
};

impl App {
    pub(crate) fn mouse(&mut self, event: MouseEvent) {
        if mouse_pick(self, event) {
            return;
        }

        self.mouse_inner(event);
        self.take_mcp_login();

        if !matches!(event.kind, MouseEventKind::Moved) {
            self.backup();
        }
    }

    pub(super) fn mouse_inner(&mut self, event: MouseEvent) {
        let at = Position {
            x: event.column,
            y: event.row,
        };

        self.preview.hover = Some(at);

        let right = crate::ui::context_menu::is_click(event);

        if right {
            mouse_context(self, event, at);
            return;
        }

        // ctrl+click on a URL anywhere on screen: the browser
        if let Some(done) = mouse_overlays(self, event, at) {
            return done;
        }

        let down = matches!(event.kind, MouseEventKind::Down(MouseButton::Left));
        if mouse_agent_form(self, event, at, down) {
            return;
        }

        if self.overlays.modal.is_some() {
            click_modal_button(self, at, down);
            return;
        }

        if down {
            self.compose_files_release(at);
        }

        // what floats is over the form too
        let side = &self.code_tab.side;
        if (side.menu_open() || side.terminals.floats()) && self.code_panes_mouse(event) {
            return;
        }

        if self.code_form_mouse(event, at, down) || self.code_panes_mouse(event) || self.code_mouse(event) {
            return;
        }

        if mouse_navigation(self, event, at, down) {
            return;
        }

        if self.compose_files_mouse(event, at) {
            return;
        }

        if self.compose_side_mouse(event, at) {
            return;
        }

        if mouse_compose(self, event, at, down) {
            return;
        }

        let list = self.preview.regions.list;
        let in_list = list.contains(at);
        let in_preview = self.preview.regions.preview.contains(at);

        // a filter input in edit: its own mouse (cursor, selection + copy)
        mouse_lists(self, event, at, list, in_list, in_preview);
    }
}

/// A right click: a thread card's actions, elsewhere the screen's context menu. An open one moves to the click.
fn mouse_context(app: &mut App, event: MouseEvent, at: Position) {
    if let Some(ctx) = app.overlays.ctx.as_mut() {
        let out = ctx.mouse(event);
        let close = matches!(out, crate::ui::context_menu::Out::Close);

        app.ctx_out(out);

        if !close {
            return;
        }
    }

    if app.overlays.modal.is_some() || app.overlays.menu.is_some() {
        return;
    }

    // the terminals have their keys on the screen, the small menu is one already
    let side = &app.code_tab.side;
    if app.code_open() && (side.menu_open() || side.layout.panel.contains(at)) {
        return;
    }

    // the popup's host rows (worktrees, claude) have this screen's menu
    let list = &app.thread_list.tlist;
    let host_row = !list.view.cards() && !list.modal() && list.list.contains(at);
    if !host_row && app.threads_popup_mouse(event, at) {
        return;
    }

    if host_row && let Some(i) = mouse_lists::thread_row_at(app, event) {
        app.thread_list.tcursor = i;
    }

    app.open_ctx();
}

pub(super) fn mouse_navigation(app: &mut App, event: MouseEvent, at: Position, down: bool) -> bool {
    if down && app.preview.regions.badge.contains(at) {
        app.open_notifications();
        return true;
    }

    if down && app.click_code_chip(at) {
        return true;
    }

    if down && let Some(&(_, tab)) = app.preview.regions.tabs.iter().find(|(rect, _)| rect.contains(at)) {
        app.switch_tab(tab);
        app.tabs_focus = false;
        return true;
    }

    // the sequences / agents sub-tab: the rail left of it is the settings'
    let settings_bar = matches!(app.tab, Tab::Sequences | Tab::Agents) && !app.sub_area.contains(at);

    if app.compose.screen == Screen::Pick && (app.tab == Tab::Settings || settings_bar) {
        app.tabs_focus = false;

        let action = app
            .settings
            .as_mut()
            .map_or(crate::features::settings::Action::None, |settings| {
                settings.mouse(event)
            });

        app.settings_action(action);
        app.sync_settings_sub();
        return true;
    }

    false
}

pub(super) fn mouse_overlays(app: &mut App, event: MouseEvent, at: Position) -> Option<()> {
    if mouse_link(app, event, at) {
        return Some(());
    }

    if let Some(ctx) = app.overlays.ctx.as_mut() {
        if matches!(
            event.kind,
            MouseEventKind::Down(_) | MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
        ) {
            let out = ctx.mouse(event);

            app.ctx_out(out);
        }

        return Some(());
    }

    if let Some(menu) = app.overlays.menu.as_mut() {
        let action = menu.mouse(event);

        return {
            app.menu_action(action);
            Some(())
        };
    }

    if app.threads_popup_mouse(event, at) {
        return Some(());
    }

    if app.overlays.modal.is_none()
        && app.compose.screen == Screen::Pick
        && app.tab == Tab::Sequences
        && app.sub_area.contains(at)
    {
        app.tabs_focus &= !matches!(event.kind, MouseEventKind::Down(_));

        let output = app.sequences_tab.mouse(event);

        return {
            app.sequences_out(output);
            Some(())
        };
    }

    if app.overlays.modal.is_none()
        && app.compose.screen == Screen::Pick
        && app.tab == Tab::Merge
        && app.merge_area.contains(at)
    {
        app.tabs_focus &= !matches!(event.kind, MouseEventKind::Down(_));

        let output = app.merge_tab.mouse(event);

        return {
            app.merge_out(output);
            Some(())
        };
    }

    None
}

pub(super) fn mouse_link(app: &mut App, event: MouseEvent, at: Position) -> bool {
    if matches!(event.kind, MouseEventKind::Down(MouseButton::Left))
        && event.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER)
        && let Some(url) = crate::ui::urls::at(&app.preview.last_frame, at)
    {
        crate::infra::browser::open_url(&url);
        app.toast(format!("open {url}"), false);
        return true;
    }

    false
}

pub(super) fn click_modal_button(app: &mut App, at: Position, down: bool) {
    if !down {
        return;
    }

    if let Some(&(_, yes)) = app.preview.regions.buttons.iter().find(|(rect, _)| rect.contains(at))
        && matches!(app.overlays.modal, Some(Modal::Confirm { .. }))
        && let Some(Modal::Confirm { action, .. }) = app.overlays.modal.take()
    {
        answer_confirm(app, yes, action);
    }
}

pub(super) fn answer_confirm(app: &mut App, yes: bool, action: super::ConfirmAction) {
    if yes {
        app.confirmed(action);
    } else {
        app.declined(action);
    }
}

pub(super) fn mouse_pick(app: &mut App, event: MouseEvent) -> bool {
    let Some(panel) = app.overlays.notes_panel.as_mut() else {
        return false;
    };

    if matches!(event.kind, MouseEventKind::Down(_)) {
        let pick = panel.click(Position {
            x: event.column,
            y: event.row,
        });

        app.notes_pick(pick);
    }

    true
}
