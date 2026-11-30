//! The projects as a section of the settings: the settings feature draws its rail, the
//! projects feature the rest. `Tab::Projects` = the settings tab with that sub-tab open.

use super::{App, Frame, KeyEvent, Rect};
use crate::features::settings::Sub;

impl App {
    /// The settings with the projects sub-tab open (made if missing), the keys in the list.
    pub(super) fn open_projects_sub(&mut self) {
        let settings = self
            .settings
            .get_or_insert_with(|| crate::features::settings::Settings::new(self.settings_path.clone()));

        settings.switch(Sub::Projects);
        settings.rail = false;
    }

    /// A key of the projects section: the settings' rail, else the projects list.
    pub(super) fn projects_key(&mut self, key: KeyEvent) {
        if self.settings_bar() {
            self.settings_key(key);
            return;
        }

        let output = self.project_selection.projects_tab.key(key);

        self.projects_out(output);
    }

    /// The settings' rail left, the projects right of it.
    pub(super) fn draw_projects_sub(&mut self, frame: &mut Frame<'_>, area: Rect) {
        let bar = self.settings_bar();

        if let Some(settings) = &mut self.settings {
            settings.draw(frame, area, !self.tabs_focus);
        }

        let body = crate::features::settings::Settings::content(area);

        if self.settings_search() {
            self.project_selection.projects_area = Rect::default();
            return;
        }

        self.project_selection.projects_area = body;
        self.project_selection
            .projects_tab
            .draw(frame, body, !self.tabs_focus && !bar);
    }

    /// Help keys of the projects sub-tab.
    pub(super) fn projects_help(&self) -> &'static [(&'static str, &'static str)] {
        match &self.settings {
            Some(settings) if settings.has_keys() => settings.help(),
            _ => self.project_selection.projects_tab.hints(),
        }
    }
}
