use super::{App, Field, Outcome, Tab, worktree_of};
use crate::screens::quick_menu::Action;

impl App {
    /// A start screen tab, from the menu (here or in the thread view).
    pub(crate) fn go_home(&mut self, home: &crate::screens::quick_menu::Home) {
        use crate::screens::quick_menu::Home;
        self.overlays.modal = None;
        self.draft_selection.drafts_menu = None;

        if *home == Home::New {
            self.new_task();
        }

        self.switch_tab(match home {
            Home::New => Tab::New,
            Home::Settings => Tab::Settings,
            Home::Sequences(_) => Tab::Sequences,
        });

        if *home != Home::Settings {
            self.tabs_focus = false;
        }

        if let Home::Sequences(Some(slug)) = home {
            self.sequences_tab.open(slug);
        }
    }

    /// What the sequences tab asked for.
    pub(super) fn sequences_out(&mut self, output: crate::features::sequences::Out) {
        match output {
            crate::features::sequences::Out::None => {}
            crate::features::sequences::Out::Toast(text) => self.toast(text, false),
            // ↑ from the editor's top: the settings' sub-tab bar
            crate::features::sequences::Out::Up => match &mut self.settings {
                Some(settings) => settings.rail = true,
                None => self.tabs_focus = true,
            },
        }
    }

    /// What the merge tab asked for.
    pub(super) fn merge_out(&mut self, output: crate::screens::merge::merge_tab::Out) {
        use crate::screens::merge::merge_tab::Out;

        match output {
            Out::None | Out::Back => {}
            Out::Toast(text) => self.toast(text, false),
            // 0 thread: the new-thread view, the task written; the owner sends it
            Out::Compose(task) => self.compose_task(&task),
        }
    }

    fn compose_task(&mut self, task: &str) {
        // a task typed before stays as a draft of its own
        if !self.draft().is_empty() && !self.new_task() {
            return;
        }

        self.compose.prompt.set_text(task);
        self.compose.prompt.move_end();
        self.switch_tab(Tab::New);
        self.tabs_focus = false;
        self.compose.field = Field::Prompt;
        self.toast("the task is written: pick agents, send", false);
    }

    pub(super) fn menu_action(&mut self, action: crate::screens::quick_menu::Action) {
        if let crate::screens::quick_menu::Action::Command(index) = &action
            && run_menu_command(self, *index)
        {
            return;
        }

        match action {
            Action::None => return,
            // home: the start screen is home
            Action::Home(home) => self.go_home(&home),
            Action::Jump(card, ts) => {
                crate::domain::search::jump_to(&card.id, ts);
                self.outcome = Some(Outcome::Resume(Box::new(worktree_of(&card))));
            }
            Action::Up => self.code_tab.side.reopen_menu(),
            Action::Close | Action::Back | Action::Command(_) => {}
        }

        self.overlays.menu = None;
    }
}

fn run_menu_command(app: &mut App, index: usize) -> bool {
    let Some(action) = app.overlays.menu_cmds.get(index).map(|command| command.act) else {
        return false;
    };

    app.overlays.menu = None;
    app.run(action);
    true
}
