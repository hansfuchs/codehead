use super::{App, Field, Modal, Screen, Tab};

impl App {
    pub(crate) fn paste(&mut self, text: &str) {
        self.paste_inner(text);
        self.backup();
    }

    /// An open picker takes the text into its filter, a menu without one drops it. False: 0 open.
    fn picker_paste(&mut self, text: &str) -> bool {
        let line = text.lines().next().unwrap_or_default().trim();

        if self.overlays.menu.is_some() || self.overlays.ctx.is_some() || self.draft_selection.drafts_menu.is_some() {
            return true;
        }

        if let Some(picker) = &mut self.repository.repo_pick {
            picker.paste(line);
            return true;
        }

        if let Some(menu) = &self.repository.where_menu {
            let query = format!("{}{line}", menu.query);

            super::where_menu::filter_where_menu(self, query);
            return true;
        }

        let Some(menu) = &mut self.issues.menu else {
            return false;
        };

        menu.query.push_str(line);
        menu.cursor = 0;
        menu.offset = 0;

        true
    }

    pub(super) fn paste_inner(&mut self, text: &str) {
        self.settings_typed |= self.compose.screen == Screen::Pick && self.tab == Tab::Settings;

        if let Some(Modal::Agent(form)) = &mut self.overlays.modal
            && let Some(input) = form.text()
        {
            input.insert(text);
            return;
        }

        if self.overlays.modal.is_some() || self.picker_paste(text) || self.code_paste(text) {
            return;
        }

        if self.threads_popup_open() {
            self.thread_list.tlist.paste(text);
            return;
        }

        if self.compose.screen == Screen::Pick && self.tab == Tab::Settings {
            paste_inner_settings(self, text);
            return;
        }

        if self.compose.screen == Screen::Pick && self.tab == Tab::Sequences {
            self.sequences_tab.paste(text);
            return;
        }

        if self.form_keys() {
            let pasted = self.compose.paster.paste(text);

            self.paste_prompt(pasted);
            return;
        }

        match self.compose.screen {
            Screen::Compose if self.compose.field == Field::Title => self.compose.title.insert(text),
            // like the thread view: a paste on any other field goes to the prompt
            Screen::Compose => {
                let pasted = self.compose.paster.paste(text);

                self.paste_prompt(pasted);
            }
            Screen::Pick if self.agent_list.afilter_editing => {
                self.agent_list.afilter_ta.insert(text);
                self.sync_afilter();
            }
            Screen::Pick if self.note_list.filter_editing => {
                self.note_list.filter_ta.insert(text);
                self.sync_filter();
            }
            Screen::Pick => {}
        }
    }
}

fn paste_inner_settings(app: &mut App, text: &str) {
    if let Some(settings) = &mut app.settings {
        settings.paste(text);
    }
}
