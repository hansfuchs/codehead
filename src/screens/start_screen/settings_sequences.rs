//! The sequences editor and the agents as sections of the settings: the settings feature draws its
//! rail, the sequences feature / the agent cards the rest. `Tab::Sequences`, `Tab::Agents` = the settings
//! tab with that sub-tab open.

use super::{App, Frame, KeyEvent, Rect, Tab};
use crate::features::settings::Sub;
use crate::ui::theme;

impl App {
    /// The tab follows the settings' sub-tab: sequences open → `Tab::Sequences`, agents → `Tab::Agents`,
    /// another → settings.
    pub(super) fn sync_settings_sub(&mut self) {
        if !matches!(self.tab, Tab::Settings | Tab::Sequences | Tab::Agents) {
            return;
        }

        let to = match self.settings.as_ref().map(|settings| settings.sub) {
            Some(Sub::Sequences) => Tab::Sequences,
            Some(Sub::Agents) => Tab::Agents,
            _ => Tab::Settings,
        };
        if to == self.tab {
            return;
        }

        self.tab = to;

        match to {
            Tab::Sequences => self.sequences_tab.enter(),
            Tab::Agents => self.refresh_agents(),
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
            && matches!(self.tab, Tab::Settings | Tab::Sequences | Tab::Agents)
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

    /// The settings with SUB open (made if missing), the keys in its content.
    pub(super) fn open_settings_sub(&mut self, sub: Sub) {
        let settings = self
            .settings
            .get_or_insert_with(|| crate::features::settings::Settings::new(self.settings_path.clone()));

        settings.switch(sub);
        settings.rail = false;
    }

    /// A key of the agents section: the settings' rail, else the agent cards.
    pub(super) fn agents_sub_key(&mut self, key: KeyEvent) {
        if self.settings_bar() {
            self.settings_key(key);
        } else {
            self.agents_key(key);
        }
    }

    /// The settings' rail left, the agent cards (and their preview) right of it.
    pub(super) fn draw_agents_sub(&mut self, frame: &mut Frame<'_>, area: Rect) -> Option<Rect> {
        if let Some(settings) = &mut self.settings {
            settings.draw(frame, area, !self.tabs_focus);
        }

        // the search covers the section
        self.sub_area = match &self.settings {
            Some(settings) if !self.settings_search() => theme::outdent(settings.content(area)),
            _ => Rect::default(),
        };

        (self.sub_area.width > 0).then_some(self.sub_area)
    }

    /// A key of the sequences section: the settings' rail, else the editor.
    pub(super) fn sequences_key(&mut self, key: KeyEvent) {
        if self.settings_bar() {
            self.settings_key(key);
            return;
        }

        let output = self.sequences_tab.key(key);

        self.sequences_out(output);
    }

    /// The settings' rail left, the sequences editor right of it.
    pub(super) fn draw_sequences_sub(&mut self, frame: &mut Frame<'_>, area: Rect) {
        let bar = self.settings_bar();

        if let Some(settings) = &mut self.settings {
            settings.draw(frame, area, !self.tabs_focus);
        }

        // the search covers the section
        self.sub_area = match &self.settings {
            Some(settings) if !self.settings_search() => theme::outdent(settings.content(area)),
            _ => Rect::default(),
        };

        if !self.sub_area.is_empty() {
            self.sequences_tab.draw(frame, self.sub_area, !self.tabs_focus && !bar);
        }
    }

    /// Help keys of the sequences sub-tab.
    pub(super) fn sequences_help(&self) -> &'static [(&'static str, &'static str)] {
        match &self.settings {
            Some(settings) if settings.has_keys() => settings.help(),
            _ => self.sequences_tab.help(),
        }
    }
}
