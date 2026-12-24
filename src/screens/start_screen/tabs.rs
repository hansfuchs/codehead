use super::{App, KeyCode, KeyEvent, KeyModifiers, Screen, Tab, styles};

impl App {
    /// The tab the header shows as active.
    pub(super) fn cur_tab(&self) -> Tab {
        match (self.compose.screen, self.tab) {
            (Screen::Compose, _) => Tab::New,
            (_, Tab::Sequences | Tab::Agents) => Tab::Settings,
            (_, tab) => tab,
        }
    }

    pub(super) fn switch_tab(&mut self, tab: Tab) {
        self.repository.where_menu = None;
        self.issues.menu = None;
        self.sequence_selection.sequence_menu = None;
        self.repository.repo_pick = None;
        self.draft_selection.drafts_menu = None;
        self.task_access.panel = None;

        self.drop_unsaved_question();

        if tab == Tab::Code {
            self.focus_editor();
        } else {
            self.leave_code();
        }

        // a tab picked: its content in view, not the threads popup over it
        self.close_threads_popup();

        // leaving the settings: their last edit applies
        if tab != Tab::Settings && self.compose.screen == Screen::Pick && self.tab == Tab::Settings {
            commit_settings(self);
        }

        if tab == Tab::New {
            self.compose.screen = Screen::Compose;
            self.load_task_sequences();
            return;
        }

        self.compose.screen = Screen::Pick;

        if tab == Tab::Agents {
            self.refresh_agents();
            self.open_settings_sub(crate::features::settings::Sub::Agents);
        }

        if tab == Tab::Merge {
            self.merge_tab.ensure();
        }

        if tab == Tab::Sequences {
            self.open_settings_sub(crate::features::settings::Sub::Sequences);
            self.sequences_tab.enter();
        }

        if tab == Tab::Settings {
            self.settings_typed = false;
            self.tabs_focus = true;
        }

        if tab == Tab::Settings && self.settings.is_none() {
            self.settings = Some(crate::features::settings::Settings::new(self.settings_path.clone()));
        }

        if tab == Tab::Settings
            && let Some(settings) = &mut self.settings
        {
            settings.revisit();
        }

        self.tab = tab;
        self.sync_settings_sub();
        self.note_list.filter_editing = false;
        self.preview.pscroll = 0;
    }

    pub(super) fn settings_action(&mut self, action: crate::features::settings::Action) {
        use crate::features::settings::Action;

        match action {
            Action::Header => self.tabs_focus = true,
            Action::None => {}
        }

        self.apply_settings();
    }

    /// Settings the form wrote to codehead.toml: live now.
    pub(super) fn apply_settings(&mut self) {
        let Some(file) = self
            .settings
            .as_mut()
            .and_then(crate::features::settings::Settings::take_applied)
        else {
            return;
        };

        {
            apply_config(self, file);
        }
    }

    pub(super) fn settings_key(&mut self, key: KeyEvent) {
        let action = self
            .settings
            .as_mut()
            .map_or(crate::features::settings::Action::None, |settings| settings.key(key));

        self.settings_action(action);
        self.sync_settings_sub();
    }

    pub(super) fn preview_key(&mut self, key: KeyEvent) -> bool {
        if (self.note_list.filter_editing || self.thread_list.tlist.filtering || self.agent_list.afilter_editing)
            && !matches!(key.code, KeyCode::PageUp | KeyCode::PageDown)
        {
            return false;
        }

        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let half = (self.preview.regions.preview.height / 2).max(1);

        match key.code {
            KeyCode::PageDown => self.preview.pscroll = self.preview.pscroll.saturating_add(half * 2),
            KeyCode::PageUp => self.preview.pscroll = self.preview.pscroll.saturating_sub(half * 2),
            KeyCode::Down if shift => self.preview.pscroll = self.preview.pscroll.saturating_add(1),
            KeyCode::Up if shift => self.preview.pscroll = self.preview.pscroll.saturating_sub(1),
            _ => return false,
        }

        true
    }

    pub(super) fn tabs_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Right | KeyCode::Char('l') => self.switch_tab(self.cur_tab().next()),
            KeyCode::Left | KeyCode::Char('h') => self.switch_tab(self.cur_tab().prev()),
            KeyCode::Down | KeyCode::Enter | KeyCode::Char('j') => {
                focus_content(self);
            }
            // esc: the top level already (esc esc quits); q: 0 quit (menu → quit codehead)
            KeyCode::Up | KeyCode::Esc => {}
            // any other key goes to the tab's content; settings: 0, a letter there would edit a field
            _ if self.compose.screen == Screen::Compose => {
                self.tabs_focus = false;
                self.compose.field = self.fields()[0];
                self.compose_key(key);
            }
            _ if self.tab != Tab::Settings => {
                self.tabs_focus = false;
                self.pick_content_key(key);
            }
            _ => {}
        }
    }

    /// A key for the content of the current tab of the pick screen (0 tabs row focus).
    pub(super) fn pick_content_key(&mut self, key: KeyEvent) {
        match self.tab {
            Tab::Notes => self.notes_key(key),
            Tab::Code => self.code_key(key),
            // ↑ on the 1st filter line: the tab row
            Tab::Merge if key.code == KeyCode::Up && self.merge_tab.list_at_top() => self.tabs_focus = true,
            Tab::Merge => {
                let output = self.merge_tab.key(key);

                self.merge_out(output);
            }
            Tab::Agents => self.agents_sub_key(key),
            Tab::New => self.agents_key(key),
            Tab::Settings => self.settings_key(key),
            Tab::Sequences => self.sequences_key(key),
        }
    }
}

fn focus_content(app: &mut App) {
    app.tabs_focus = false;

    if app.compose.screen == Screen::Compose {
        app.compose.field = app.fields()[0];
    } else if matches!(app.tab, Tab::Settings | Tab::Sequences | Tab::Agents)
        && let Some(settings) = &mut app.settings
    {
        // the rail first: ↑↓ picks a section, → goes in
        settings.rail = true;
    }

    // the merge tab: its PRs first (↑ on the 1st PR: the filter lines)
    if app.compose.screen == Screen::Pick && app.tab == Tab::Merge {
        app.merge_tab.focus_list();
    }

    // the agents tab: its space row first
    app.agent_list.space_focus = app.compose.screen == Screen::Pick && app.agent_space_shown();
}

fn apply_config(app: &mut App, file: crate::infra::config::File) {
    // tests: 0 change to the process-wide config other tests read
    if !cfg!(test) {
        crate::infra::config::apply(file);
    }

    app.cfg.prefix = crate::infra::config::prefix();
    let notes = crate::infra::config::notes();

    if app.cfg.notes != notes {
        app.cfg.notes = notes;
        app.note_list.selected.clear();
        app.reload_notes();
    }

    app.agent_list.styles = styles::load(&styles::dir());
    app.agent_list.global_style = styles::global_name();
}

fn commit_settings(app: &mut App) {
    if let Some(settings) = app.settings.as_mut() {
        settings.commit();
    }

    app.apply_settings();
}
