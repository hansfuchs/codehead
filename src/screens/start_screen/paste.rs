use super::{App, Field, Modal, Screen, Tab};

impl App {
    pub(crate) fn paste(&mut self, text: &str) {
        self.paste_inner(text);
        self.backup();
    }

    pub(super) fn paste_inner(&mut self, text: &str) {
        self.settings_typed |= self.compose.screen == Screen::Pick && self.tab == Tab::Settings;

        if let Some(Modal::Agent(form)) = &mut self.overlays.modal
            && let Some(input) = form.text()
        {
            input.insert(text);
            return;
        }

        if self.overlays.modal.is_some() || self.code_paste(text) {
            return;
        }

        if self.compose.screen == Screen::Pick && self.tab == Tab::Settings {
            paste_inner_settings(self, text);
            return;
        }

        if self.compose.screen == Screen::Pick && self.tab == Tab::Flows {
            self.flows_tab.paste(text);
            return;
        }

        if self.sidebar_keys() {
            paste_inner_threads(self, text);
            return;
        }

        match self.compose.screen {
            Screen::Compose if self.compose.field == Field::Title => self.compose.title.insert(text),
            // like the thread view: a paste on any other field goes to the prompt
            Screen::Compose => {
                let pasted = self.compose.paster.paste(text);

                self.paste_prompt(pasted);
            }
            Screen::Pick if self.tab == Tab::Agents => {
                // like a typed letter: the cards get the keys
                self.agent_list.space_focus = false;
                self.agent_list.afilter_ta.insert(text);
                self.sync_afilter();
            }
            Screen::Pick if self.tab == Tab::Notes => {
                self.note_list.filter_ta.insert(text);
                self.sync_filter();
            }
            Screen::Pick => {}
        }
    }
}

fn paste_inner_threads(app: &mut App, text: &str) {
    if app.thread_list.tlist.paste(text) {
        app.thread_list.tcursor = 0;
    }
}

fn paste_inner_settings(app: &mut App, text: &str) {
    if let Some(settings) = &mut app.settings {
        settings.paste(text);
    }
}
