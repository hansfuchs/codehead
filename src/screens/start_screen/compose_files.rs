//! The new task's files tab: its attachments (pasted images, long pastes, dropped files) with
//! their previews, the files tab of a thread before the thread exists. ⏎: the path into the
//! prompt; esc: back to the task.

use super::{App, Field, Frame, KeyCode, KeyEvent, MouseEvent, Position, Rect, Screen};
use crate::features::files::{Act, View};

impl App {
    /// The files tab of the task opens (its attachments as the list).
    pub(super) fn open_compose_files(&mut self) {
        let mut view = View::attachments(&self.cfg.cwd);

        view.set_attached(&self.compose.files);
        self.compose.attachments = Some(view);
    }

    /// The task's files tab open.
    pub(super) fn compose_files_open(&self) -> bool {
        self.compose.screen == Screen::Compose && self.compose.attachments.is_some()
    }

    /// AREA: the task below its drafts row.
    pub(super) fn draw_compose_files(&mut self, frame: &mut Frame, area: Rect) {
        let files = self.compose.files.clone();

        if let Some(view) = self.compose.attachments.as_mut() {
            view.set_attached(&files);
            view.poll();
            view.draw(frame, area);
        }
    }

    /// A key of the open files tab. True: it took the key.
    pub(super) fn compose_files_key(&mut self, key: KeyEvent) -> bool {
        if !self.compose_files_open() || self.overlays.modal.is_some() || self.tabs_focus {
            return false;
        }

        let Some(view) = self.compose.attachments.as_mut() else {
            return false;
        };

        if key.code == KeyCode::Esc && key.modifiers.is_empty() && !view.typing() {
            self.compose.attachments = None;
            self.compose.field = Field::Drafts;
            return true;
        }

        // tab / shift+tab and the main tabs: the screen's own keys
        if matches!(key.code, KeyCode::Tab | KeyCode::BackTab | KeyCode::F(_)) {
            return false;
        }

        let act = view.key(key);

        compose_files_act(self, act);

        true
    }

    /// A mouse event over the open files tab. True: it took it.
    pub(super) fn compose_files_mouse(&mut self, event: MouseEvent, at: Position) -> bool {
        if !self.compose_files_open() || self.overlays.modal.is_some() {
            return false;
        }

        // the drafts row (its files button: back to the task) and the tabs row: their own clicks
        if at.y < self.preview.regions.attachments_area.y {
            return false;
        }

        if let Some(view) = self.compose.attachments.as_mut() {
            view.mouse(event);
        }

        true
    }
}

fn compose_files_act(app: &mut App, act: Act) {
    match act {
        Act::None => {}
        Act::Toast(toast) => app.toast(toast, false),
        Act::Prompt(path) => {
            let shown = super::tilde(&path.display().to_string());

            app.compose.attachments = None;
            app.compose.field = Field::Prompt;
            app.compose.prompt.insert(&format!("{shown} "));
            app.toast(format!("in the prompt: {shown}"), false);
        }
        Act::Open(path) | Act::Yazi(path) => open_outside(app, &path),
    }
}

/// e: the file in the IDE (a GUI one: a terminal one needs a thread view to suspend into).
fn open_outside(app: &mut App, path: &std::path::Path) {
    let Some(editor) = crate::infra::editor::find() else {
        app.toast("IDE: 0 found · setting editor (code, cursor, zed, idea …)", true);
        return;
    };

    if editor.kind.in_terminal() {
        app.toast("IDE: a terminal editor opens from a thread's files tab", true);
        return;
    }

    let dir = path.parent().unwrap_or(path);
    let file = path.display().to_string();
    let args = crate::infra::editor::args_at(editor.kind, dir, &file, 1);

    if let Err(error) = crate::infra::editor::spawn(&editor, &args) {
        app.toast(format!("IDE: {error}"), true);
    }
}

#[cfg(test)]
#[path = "start_screen_compose_files_tests.rs"]
mod tests;
