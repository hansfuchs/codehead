//! The new task's files tab: its attachments (pasted images, long pastes, dropped files) with
//! their previews, the files tab of a thread before the thread exists. enter: the path into the
//! prompt; esc: back to the task.

use super::{App, Field, Frame, KeyCode, KeyEvent, MouseEvent, Position, Rect, Screen};
use crate::features::files::{Act, View};

/// From this width the task's files show right of the task, always (narrower: a tab of their own).
pub(super) const WIDE_TASK: u16 = 200;

/// AREA of the task on a wide screen: the task left (3/5, min. 100 columns), the files right.
pub(super) fn split_task(area: Rect) -> Option<(Rect, Rect)> {
    if area.width < WIDE_TASK {
        return None;
    }

    let form = (area.width * 3 / 5).max(100);
    let gap = 2;
    let task = Rect { width: form, ..area };
    let side = Rect {
        x: area.x + form + gap,
        width: area.width.saturating_sub(form + gap),
        ..area
    };

    Some((task, side))
}

impl App {
    /// The files tab of the task opens (its attachments as the list), with the keys.
    pub(super) fn open_compose_files(&mut self) {
        let mut view = self
            .compose
            .side_files
            .take()
            .unwrap_or_else(|| View::attachments(&self.cfg.cwd));

        view.set_attached(&self.compose.files);
        self.compose.attachments = Some(view);
    }

    /// The files tab gives the keys back to the task (a wide screen: its pane stays in view).
    pub(super) fn close_compose_files(&mut self) {
        self.compose.side_files = self.compose.attachments.take();
        self.compose.field = Field::Drafts;
    }

    /// A wide screen: the files pane right of the task, the keys on it or on the task.
    pub(super) fn draw_compose_side(&mut self, frame: &mut Frame, area: Rect) {
        let files = self.compose.files.clone();
        let cwd = self.cfg.cwd.clone();
        let focused = self.compose.attachments.is_some();

        let view = match self.compose.attachments.as_mut() {
            Some(view) => view,
            None => self.compose.side_files.get_or_insert_with(|| View::attachments(&cwd)),
        };

        view.set_attached(&files);
        view.poll();
        view.draw(frame, area);

        // idle: the list dims (0 keys on it), a clicked file's preview stays readable
        let list = view.list_area();

        if !focused && view.count() > 0 {
            let rows = Rect {
                y: area.y,
                height: list.bottom().saturating_sub(area.y),
                ..list
            };

            crate::ui::theme::dim(frame.buffer_mut(), rows);
        } else if !focused {
            crate::ui::theme::dim(frame.buffer_mut(), area);
        }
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
            self.close_compose_files();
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

    /// A click outside the open files tab (the prompt, a sidebar, a tab): the files give the keys
    /// back, the clicked element takes them. The files button: its own toggle.
    pub(super) fn compose_files_release(&mut self, at: Position) {
        let regions = &self.preview.regions;
        if !self.compose_files_open() || regions.attachments_area.contains(at) || regions.files_button.contains(at) {
            return;
        }

        self.compose.side_files = self.compose.attachments.take();
    }

    /// A mouse event over the open files tab. True: it took it.
    pub(super) fn compose_files_mouse(&mut self, event: MouseEvent, at: Position) -> bool {
        if !self.compose_files_open() || self.overlays.modal.is_some() {
            return false;
        }

        // the drafts row (its files button: back to the task) and the tabs row: their own clicks;
        // a wide screen: the task left of the files pane, its own clicks too
        let pane = self.preview.regions.attachments_area;
        if at.y < pane.y || at.x < pane.x {
            return false;
        }

        let toast = self.compose.attachments.as_mut().and_then(|view| {
            view.mouse(event);
            view.take_toast()
        });

        if let Some(toast) = toast {
            self.toast(toast, false);
        }

        true
    }

    /// The mouse over the wide screen's idle files pane: a click on a file previews it, the
    /// wheel scrolls; the keys stay on the task. A click on the filter: the files take the keys
    /// (typing). True: it took the event.
    pub(super) fn compose_side_mouse(&mut self, event: MouseEvent, at: Position) -> bool {
        let pane = self.preview.regions.attachments_area;
        if self.compose.screen != Screen::Compose || self.compose.attachments.is_some() || !pane.contains(at) {
            return false;
        }

        let Some(view) = self.compose.side_files.as_mut() else {
            return false;
        };

        view.mouse(event);

        if view.typing() {
            self.open_compose_files();
        }

        true
    }
}

fn compose_files_act(app: &mut App, act: Act) {
    match act {
        Act::None => {}
        Act::Toast(toast) => app.toast(toast, false),
        Act::Prompt(path) => {
            let shown = super::tilde(&path);

            app.compose.side_files = app.compose.attachments.take();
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
