//! The task's access row: the sandbox access of the new thread (the settings' defaults, the
//! owner's changes for this task on top). Enter / click: the access panel.

use super::{App, Field, Frame, KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind, Position, Rect, Style};
use crate::domain::sandbox_access::Access;

impl App {
    /// A key on the access row: enter / space the panel, ↑↓ the next field.
    pub(super) fn task_access_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter | KeyCode::Char(' ') => self.open_task_access(),
            KeyCode::Up => self.go_field(-1),
            KeyCode::Down => self.go_field(1),
            _ => {}
        }
    }

    pub(super) fn open_task_access(&mut self) {
        self.task_access.defaults = None;
        let repo = self.cfg.repo.clone().unwrap_or_else(crate::infra::config::home);

        self.task_access.panel = Some(crate::ui::access_panel::Panel::open(
            "new task",
            None,
            &self.task_access.own,
            &[repo],
        ));
    }

    pub(super) fn access_panel_key(&mut self, key: KeyEvent) {
        let Some(panel) = self.task_access.panel.as_mut() else {
            return;
        };

        let pick = panel.key(key);

        self.access_pick(pick);
    }

    /// A click while the panel is open: on a row its action, 0 close (the panel holds edits).
    pub(super) fn access_panel_click(&mut self, at: Position, down: bool) {
        let Some(panel) = self.task_access.panel.as_mut() else {
            return;
        };

        if !down {
            return;
        }

        let pick = panel.mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: at.x,
            row: at.y,
            modifiers: ratatui::crossterm::event::KeyModifiers::NONE,
        });

        self.access_pick(pick);
    }

    fn access_pick(&mut self, pick: crate::ui::access_panel::Pick) {
        use crate::ui::access_panel::Pick;

        match pick {
            Pick::Stay => {}
            Pick::Close => self.task_access.panel = None,
            Pick::Save(access) => {
                self.task_access.own = access;
                self.task_access.panel = None;
            }
        }
    }

    /// The settings' defaults for the repo, read again after 2 s.
    pub(super) fn read_access_defaults(&mut self) {
        let fresh = self
            .task_access
            .defaults
            .as_ref()
            .is_some_and(|(read, _)| read.elapsed() < std::time::Duration::from_secs(2));

        if !fresh {
            let settings = crate::infra::config::sandbox();
            let defaults = crate::domain::sandbox_access::defaults_in(&settings, self.cfg.repo.as_deref());

            self.task_access.defaults = Some((std::time::Instant::now(), defaults));
        }
    }

    /// The access of the new thread: the defaults, the owner's changes for this task on top.
    pub(super) fn applied_access(&self) -> Access {
        let defaults = self
            .task_access
            .defaults
            .as_ref()
            .map_or_default(|(_, defaults)| defaults.clone());

        crate::domain::sandbox_access::effective(&defaults, &self.task_access.own)
    }

    /// The access row in ROW: the template and the count of paths, the template's help.
    pub(super) fn draw_task_access(&mut self, frame: &mut Frame<'_>, row: Rect, chip: Style) {
        let applied = self.applied_access();

        let changed = if self.task_access.own.is_empty() {
            "the settings' default"
        } else {
            "this task's own"
        };

        let text = format!("{} · {changed} · enter: per repo", applied.template().help());

        super::compose_draw::draw_chip_row(
            chip,
            frame,
            row,
            "",
            self.compose.field == Field::Access,
            &applied.summary(),
            text,
        );
        self.preview.regions.access_row = row;
    }
}
