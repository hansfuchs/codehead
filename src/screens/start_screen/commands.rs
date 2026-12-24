use super::{Act, App, Cmd, Field, Screen, StartCtx, Tab};

impl App {
    pub(crate) fn set_prompt(&mut self, text: &str) {
        self.compose.prompt.set_text(text);
        self.backup();
    }

    pub(crate) fn prompt_text(&self) -> String {
        self.compose.prompt.text()
    }

    pub(super) fn commands(&self) -> (Vec<Cmd>, Vec<(&'static str, &'static str)>) {
        match (self.compose.screen, self.tab) {
            // the threads popup: its list's letters, its menu
            _ if self.threads_popup_open() => commands_threads(),
            (Screen::Compose, _) => commands_compose(),
            (Screen::Pick, Tab::Notes) => commands_notes(),
            (Screen::Pick, Tab::Code) => commands_code(crate::features::code::live(&self.code_tab.dir)),
            (Screen::Pick, Tab::Agents | Tab::New) => commands_agents(self),
            (Screen::Pick, Tab::Merge) => commands_merge(),
            (Screen::Pick, Tab::Sequences) => commands_sequences(),
            (Screen::Pick, Tab::Settings) => commands_settings(),
        }
    }

    /// Ctrl+.: the commands of this screen; the agents field: the card's sequence first.
    pub(super) fn open_ctx(&mut self) {
        use crate::ui::context_menu::Item;

        if let Some((title, items)) = self.request_menu() {
            let items = items.into_iter().map(|item| item.map(StartCtx::Request)).collect();

            self.overlays.ctx = crate::ui::context_menu::Menu::new(title, items);
            return;
        }

        let mut items = Vec::new();

        let title = match self.cur_tab() {
            _ if self.threads_popup_open() => "threads",
            Tab::Code => "code",
            Tab::New => "task",
            Tab::Notes => "notes",
            Tab::Merge => "merge",
            Tab::Agents => "agents",
            Tab::Sequences => "sequences",
            Tab::Settings => "settings",
        };

        if self.compose.screen == Screen::Compose
            && !self.tabs_focus
            && self.compose.field == Field::Agents
            && self.agent_list.agents.get(self.compose.pick_cursor).is_some()
        {
            items.push(Item::new(
                "sequence of this agent (a sequence picks the agent)",
                "f",
                StartCtx::Sequence,
            ));
        }

        if self.compose.screen == Screen::Compose && !self.tabs_focus && self.compose.field == Field::Agents {
            items.push(Item::new("new agent", "n", StartCtx::Run(Act::NewAgent)));
        }

        let (cmds, _) = self.commands();

        items.extend(cmds.into_iter().filter(|cmd| cmd.act != Act::Quit).map(ctx_item));

        if let Some(menu) = crate::ui::context_menu::Menu::new(title, items) {
            self.overlays.ctx = Some(menu);
        }
    }

    /// The open PR has the keys: its menu, as in a thread.
    fn request_menu(&mut self) -> Option<(String, Vec<crate::ui::context_menu::Item<crate::ui::context_menu::Act>>)> {
        let on_merge = self.compose.screen == Screen::Pick && self.tab == Tab::Merge;
        if !on_merge || self.tabs_focus || self.threads_popup_open() {
            return None;
        }

        self.merge_tab.ctx_items()
    }

    pub(super) fn ctx_out(&mut self, out: crate::ui::context_menu::Out<StartCtx>) {
        use crate::ui::context_menu::Out;

        match out {
            Out::None => {}
            Out::Close => self.overlays.ctx = None,
            Out::Run(action) => {
                self.overlays.ctx = None;

                match action {
                    StartCtx::Sequence => self.open_sequence_menu(),
                    StartCtx::Run(act) => self.run(act),
                    StartCtx::Request(act) => self.run_request(act),
                }
            }
        }
    }

    fn run_request(&mut self, act: crate::ui::context_menu::Act) {
        let out = self.merge_tab.ctx_run(act);

        self.merge_out(out);
    }

    pub(super) fn open_menu(&mut self) {
        self.overlays.menu = Some(crate::screens::quick_menu::Menu::new(self.menu_items()));
    }

    /// The rows of the quick menu here; `menu_cmds` holds what they run.
    pub(super) fn menu_items(&mut self) -> Vec<crate::screens::quick_menu::Item> {
        let (mut cmds, help) = self.commands();

        cmds.extend([
            Cmd::new("u", "notifications", Act::Notifications),
            Cmd::new("b", "threads: open another one", Act::Threads),
        ]);

        let mut items: Vec<crate::screens::quick_menu::Item> = cmds
            .iter()
            .enumerate()
            .map(|(i, cmd)| crate::screens::quick_menu::Item {
                label: cmd.label.to_string(),
                key: cmd.key.to_string(),
                id: i,
                section: "this screen",
            })
            .collect();

        items.extend(
            help.iter()
                .map(|(key, label)| crate::screens::quick_menu::Item::key_row(key, label, "keys")),
        );
        items.push(crate::screens::quick_menu::Item::key_row(
            &crate::infra::config::sidebar_key().label,
            "the threads popup",
            "keys",
        ));
        self.overlays.menu_cmds = cmds;

        items
    }
}

fn ctx_item(cmd: Cmd) -> crate::ui::context_menu::Item<StartCtx> {
    crate::ui::context_menu::Item::new(
        cmd.label,
        if cmd.key == "menu" { "" } else { cmd.key },
        StartCtx::Run(cmd.act),
    )
}

fn commands_compose() -> (Vec<Cmd>, Vec<(&'static str, &'static str)>) {
    (
        vec![
            Cmd::new("ctrl+enter", "start the thread (also cmd+enter, alt+enter)", Act::Start),
            // no hotkey: ⌘→ arrives as ctrl+e in macOS terminals (it opened the editor)
            Cmd::new("menu", "edit the prompt in $EDITOR", Act::EditPrompt),
            Cmd::new("enter on notes", "pick notes", Act::OpenNotes),
            Cmd::new(
                "ctrl+s",
                "save the task as a draft for later, start over",
                Act::SaveDraft,
            ),
            Cmd::new(
                "menu",
                "reset: where from the where row, 0 notes, 0 Claude Code context (asks first)",
                Act::Reset,
            ),
            Cmd::new("ctrl+c twice", "quit", Act::Quit),
        ],
        vec![
            ("↑↓", "field (↑ on the prompt's 1st row leaves it)"),
            ("ctrl+.", "actions of the field: agents card → its sequence"),
            ("F1-F4 · alt+1-4", "main tabs"),
            ("enter", "title: next field · notes: pick · prompt: new line"),
            ("x on notes", "drop notes + Claude Code context"),
            (
                "enter",
                "where: dropdown · current branch · new branch · new worktree · recent branches · type: filter",
            ),
            ("↑↓ space", "below where: checkout · git stash boxes, 1 per row"),
            ("@", "prompt: agent names (↑↓ enter, esc)"),
            ("ctrl+v", "prompt: clipboard image → [Image #n] (dropped path too)"),
            ("←→ space", "agents: move · pick / unpick"),
            ("shift+←→↑↓", "select text"),
            ("mouse", "click: cursor · drag: select + copy"),
            ("dbl / triple", "select word / line"),
            ("bksp", "remove char or selection"),
            ("ctrl+shift+a c x v", "all · copy · cut · paste"),
            ("ctrl+a e · ⌘←→", "row start · row end"),
            ("ctrl+u k · ⌘⌫", "delete to row start · row end"),
            ("ctrl+z · ⌘z", "undo"),
            ("ctrl+shift+z · ⌘⇧z · ctrl+y", "redo"),
            ("ctrl+←→", "word left / right"),
        ],
    )
}

fn commands_notes() -> (Vec<Cmd>, Vec<(&'static str, &'static str)>) {
    (
        vec![
            Cmd::new("ctrl+f", "search by name or content", Act::Filter),
            Cmd::new("d", "delete the note / folder under the cursor", Act::DeleteNote),
            Cmd::new("e", "edit the note in $EDITOR", Act::EditNote),
            Cmd::new("y", "copy the picked note paths", Act::CopyPaths),
            Cmd::new("x", "clear the selection", Act::ClearSelection),
            Cmd::new("c", "collapse all folders", Act::CollapseAll),
            Cmd::new("o", "expand all folders", Act::ExpandAll),
            Cmd::new("r", "reload from disk", Act::Reload),
            Cmd::new("menu", "quit codehead", Act::Quit),
        ],
        vec![
            ("↑↓", "move"),
            ("←→", "fold / unfold folder"),
            ("space", "select note / folder"),
            ("enter", "confirm selection → new (0 notes allowed)"),
            ("esc", "clear filter · back to new"),
            ("esc esc", "back to new"),
        ],
    )
}

fn commands_threads() -> (Vec<Cmd>, Vec<(&'static str, &'static str)>) {
    (
        vec![
            Cmd::new("ctrl+f", "search thread names (fuzzy)", Act::ThreadFilter),
            Cmd::new(
                "a",
                "archive: worktree + branch go (the selection too)",
                Act::Thread(crate::features::thread_list::Act::Archive),
            ),
            Cmd::new(
                "u",
                "unarchive: the host makes the worktree again",
                Act::Thread(crate::features::thread_list::Act::Unarchive),
            ),
            Cmd::new(
                "e",
                "edit: title, repo, linked repos, agents",
                Act::Thread(crate::features::thread_list::Act::Edit),
            ),
            Cmd::new(
                "d",
                "delete thread + worktree (+ branch, if pushed)",
                Act::DeleteThreads,
            ),
            Cmd::new("r", "reload", Act::Reload),
            Cmd::new("menu", "quit codehead", Act::Quit),
        ],
        vec![
            ("↑↓", "move · ↑ on the top card: view tabs, repo tabs"),
            ("←→", "previous / next repo (on the view tabs: the view)"),
            ("space", "select thread"),
            (
                "enter",
                "open thread (worktree: new task there; claude: new thread, last response as context)",
            ),
            ("ctrl+.", "actions of the thread / the selection"),
            (
                "c",
                "thread / claude session: last response in / out of the task context",
            ),
            ("F1-F4 · alt+1-4", "switch tab"),
            ("esc · tab", "clear filter · clear selection · keys back to the tab"),
        ],
    )
}

fn commands_code(in_editor: bool) -> (Vec<Cmd>, Vec<(&'static str, &'static str)>) {
    if in_editor {
        return (
            vec![
                Cmd::new("alt+1", "editor: the keys in it", Act::Editor),
                Cmd::new("menu", "quit codehead", Act::Quit),
            ],
            vec![
                ("all others", "the editor's"),
                ("F1", "codehead's, not the editor's help"),
                ("alt+2-4 / F2-F4", "switch tab"),
            ],
        );
    }

    (
        vec![
            Cmd::new("alt+1", "editor: the keys in it", Act::Editor),
            Cmd::new("menu", "quit codehead", Act::Quit),
        ],
        vec![
            ("every key", "the editor's (settings › code_editor: hx, nvim)"),
            ("alt+2-4", "switch tab"),
            ("enter", "0 editor runs: start it"),
        ],
    )
}

fn commands_agents(app: &App) -> (Vec<Cmd>, Vec<(&'static str, &'static str)>) {
    let mut commands = Vec::new();

    if app.current_upgrade().is_some() {
        commands.push(Cmd::new("u", "upgrade agent to the newer model", Act::Upgrade));
        commands.push(Cmd::new(
            "x",
            "skip / unskip the newer model: 0 mark, U leaves it",
            Act::SkipUpgrade,
        ));
    }

    if app.shown_upgrades().len() > 1 {
        commands.push(Cmd::new("U", "upgrade every agent shown with ↑", Act::UpgradeAll));
    }

    if !app.agent_list.upgraded.is_empty() {
        commands.push(Cmd::new("z", "undo the last upgrade", Act::UndoUpgrade));
    }

    commands.extend([
        Cmd::new(
            "ctrl+f",
            "search agents (fuzzy: name, harness, model)",
            Act::AgentFilter,
        ),
        Cmd::new("n", "new agent", Act::NewAgent),
        Cmd::new("e", "edit agent (also enter)", Act::EditAgent),
        Cmd::new("d", "delete agent: it leaves its threads", Act::DeleteAgent),
        Cmd::new("r", "reload", Act::Reload),
        Cmd::new("menu", "quit codehead", Act::Quit),
    ]);

    (
        commands,
        vec![
            ("↑↓←→", "move in the card grid · ↑ on top row: tabs"),
            ("enter", "edit agent"),
            ("ctrl+f", "search: enter back to the cards, esc clears first"),
            ("F1-F4 · alt+1-4", "switch tab"),
            ("esc", "clear the filter"),
        ],
    )
}

fn commands_merge() -> (Vec<Cmd>, Vec<(&'static str, &'static str)>) {
    (
        vec![
            Cmd::new("r", "read the pull requests again", Act::Reload),
            Cmd::new("menu", "quit codehead", Act::Quit),
        ],
        vec![
            ("↑↓ / j k", "move: PRs; in a PR: the things to act on"),
            ("enter", "open the PR · act (edit, dropdown, merge, update)"),
            ("o / ctrl+click", "open on GitHub"),
            ("←→", "the filter line's choice (in the PRs: the state)"),
            ("↑ on the 1st PR", "the filter lines: space, scope, state, repo, author"),
            ("[ ] · < >", "previous / next PR · previous / next view"),
            ("←→ on a row", "the merge box, the views, the checks"),
            ("esc", "back to the list"),
        ],
    )
}

fn commands_sequences() -> (Vec<Cmd>, Vec<(&'static str, &'static str)>) {
    (
        vec![
            Cmd::new("r", "read the sequence and step files again", Act::Reload),
            Cmd::new("menu", "quit codehead", Act::Quit),
        ],
        vec![
            ("←→", "sequences / steps"),
            ("enter", "sequence: its rail · step: edit"),
            ("n D R", "new · duplicate · rename"),
            (
                "d d · ctrl+d ctrl+d · r",
                "delete · reset an edited built-in · read again",
            ),
            ("m", "sequence: user ↔ repo (.codehead/sequences)"),
            ("rail: a enter J K", "add · edit · move a step"),
            ("rail: g o L + -", "gate · gate outcome · loop · loop max"),
            ("rail: s", "save a one-off as a shared step"),
            ("editor: ctrl+g ctrl+f", "gate · fork a shared step into a one-off"),
        ],
    )
}

fn commands_settings() -> (Vec<Cmd>, Vec<(&'static str, &'static str)>) {
    (
        vec![
            Cmd::new("menu", "add path alias", Act::AddAlias),
            Cmd::new("ctrl+r", "reload file", Act::Reload),
            Cmd::new("menu", "quit codehead", Act::Quit),
        ],
        vec![
            ("ctrl+f", "search every setting"),
            ("↑↓ · → ←", "section / setting · in / back to the sections"),
            ("enter", "edit: a text, a pick of options, a list of entries"),
            ("a · d d", "a list: add an entry · delete it"),
            ("ctrl+d · m", "back to the default · only changed settings"),
            ("auto", "a change applies at once"),
        ],
    )
}

impl Cmd {
    fn new(key: &'static str, label: &'static str, act: Act) -> Self {
        Self { key, label, act }
    }
}
