//! The flows editor as a section of the settings: the settings feature draws its rail, the
//! flows feature the rest. `Tab::Flows` = the settings tab with that sub-tab open.

use super::{App, Frame, KeyEvent, Rect, Tab};
use crate::features::settings::Sub;

impl App {
    /// The tab follows the settings' sub-tab: flows open → `Tab::Flows`, another → settings.
    pub(super) fn sync_settings_sub(&mut self) {
        if !matches!(self.tab, Tab::Settings | Tab::Flows) {
            return;
        }

        let sub = self.settings.as_ref().map(|settings| settings.sub);

        match (self.tab, sub) {
            (Tab::Settings, Some(Sub::Flows)) => {
                self.tab = Tab::Flows;
                self.flows_tab.enter();
            }
            (Tab::Flows, sub) if sub != Some(Sub::Flows) => self.tab = Tab::Settings,
            _ => {}
        }
    }

    /// A sign-in the mcp sub-tab or a space asked for: the plain terminal runs it
    /// (`Suspend::Login`, `Suspend::SignIn`).
    pub(super) fn take_mcp_login(&mut self) {
        let Some(settings) = self.settings.as_mut() else {
            return;
        };

        if let Some(login) = settings.mcp.take_login() {
            self.suspend = Some(super::Suspend::Login(login));
        } else if let Some(sign_in) = settings.spaces.take_sign_in() {
            self.suspend = Some(super::Suspend::SignIn {
                provider: sign_in.provider,
                name: sign_in.name,
            });
        }
    }

    /// The sign-in of `take_mcp_login` ended: the mcp sub-tab shows it, refreshes.
    pub(crate) fn mcp_login_ended(&mut self, name: &str, result: Result<bool, String>) {
        if let Some(settings) = self.settings.as_mut() {
            settings.mcp.login_ended(name, result);
        }
    }

    /// The search of the settings is open: it draws in place of the section.
    pub(super) fn settings_search(&self) -> bool {
        self.settings.as_ref().is_some_and(|settings| settings.search.is_some())
    }

    /// An esc closes something in the settings (the search, an input, a page).
    pub(super) fn settings_hold_esc(&self) -> bool {
        self.overlays.modal.is_none()
            && !self.tabs_focus
            && self.compose.screen == super::Screen::Pick
            && matches!(self.tab, Tab::Settings | Tab::Flows)
            && self
                .settings
                .as_ref()
                .is_some_and(crate::features::settings::Settings::holds_esc)
    }

    /// The settings have the keys of every section: their rail, their search.
    pub(super) fn settings_bar(&self) -> bool {
        self.settings
            .as_ref()
            .is_some_and(crate::features::settings::Settings::has_keys)
    }

    /// The settings with the flows sub-tab open (made if missing), the keys in the editor.
    pub(super) fn open_flows(&mut self) {
        let settings = self
            .settings
            .get_or_insert_with(|| crate::features::settings::Settings::new(self.settings_path.clone()));

        settings.switch(Sub::Flows);
        settings.rail = false;
    }

    /// A key of the flows section: the settings' rail, else the editor.
    pub(super) fn flows_key(&mut self, key: KeyEvent) {
        if self.settings_bar() {
            self.settings_key(key);
            return;
        }

        let output = self.flows_tab.key(key);

        self.flows_out(output);
    }

    /// The settings' rail left, the flows editor right of it.
    pub(super) fn draw_flows_sub(&mut self, frame: &mut Frame<'_>, area: Rect) {
        let bar = self.settings_bar();

        if let Some(settings) = &mut self.settings {
            settings.draw(frame, area, !self.tabs_focus);
        }

        let body = crate::features::settings::Settings::content(area);

        // the search covers the section
        if self.settings_search() {
            self.flows_area = Rect::default();
            return;
        }

        self.flows_area = body;
        self.flows_tab.draw(frame, body, !self.tabs_focus && !bar);
    }

    /// Help keys of the flows sub-tab.
    pub(super) fn flows_help(&self) -> &'static [(&'static str, &'static str)] {
        match &self.settings {
            Some(settings) if settings.has_keys() => settings.help(),
            _ => self.flows_tab.help(),
        }
    }
}
