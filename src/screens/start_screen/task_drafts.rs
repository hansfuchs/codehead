use super::{App, Draft, Field, Paster, PathBuf, Where, claude, drafts};

impl App {
    /// The task as it is now.
    pub(super) fn draft(&self) -> Draft {
        let place = self
            .cfg
            .repo
            .as_ref()
            .unwrap_or(&self.cfg.cwd)
            .file_name()
            .map_or_default(|name| name.to_string_lossy().into_owned());

        Draft {
            id: self.draft_selection.draft_id.clone(),
            saved: 0,
            place,
            repo: self.cfg.repo.as_ref().map_or_default(|repo| repo.display().to_string()),
            title: self.compose.title.text(),
            prompt: self.compose.prompt.text(),
            notes: self.note_list.selected.clone(),
            picks: self.compose.picks.clone(),
            flows: self
                .flow_selection
                .agent_flows
                .iter()
                .map(|(agent, (slug, step))| (agent.clone(), slug.clone(), *step))
                .collect(),
            device: self.compose.sidebar.device.clone(),
            space: self.task_space.picked.clone(),
            issue: self.issues.pick.clone(),
            place_choice: self
                .repository
                .wheres
                .get(self.repository.where_i)
                .map_or_default(|choice| format!("{choice:?}")),
            checkout: self.repository.checkout,
            stash: self.repository.stash,
            files: self
                .compose
                .files
                .iter()
                .filter(|(marker, _)| self.compose.prompt.text().contains(marker))
                .map(|(marker, path)| (marker.clone(), path.display().to_string()))
                .collect(),
            carry: self
                .compose
                .carry
                .iter()
                .map(|session| {
                    (
                        session.thread.clone(),
                        session.path.display().to_string(),
                        session.title.clone(),
                    )
                })
                .collect(),
            kept: self.draft_selection.draft_kept,
            author: self.draft_selection.draft_author.clone(),
            access: self.task_access.own.clone(),
        }
    }

    /// After every key, paste, click: the task to its draft file, if it changed. 0 title and
    /// 0 prompt: 0 file.
    pub(super) fn backup(&mut self) {
        if self.cfg.copy_mode || self.outcome.is_some() {
            return;
        }

        let draft = self.draft();
        let content = draft.content();
        if content == self.draft_selection.draft_saved {
            return;
        }

        if draft.is_empty() {
            drafts::remove(&self.cfg.drafts, &self.draft_selection.draft_id);
        } else if let Err(error) = drafts::save(&self.cfg.drafts, &draft) {
            self.toast(format!("draft not saved: {error}"), true);
        }

        self.draft_selection.draft_saved = content;
    }

    /// The thread started: its draft goes.
    pub(crate) fn drop_draft(&self) {
        drafts::remove(&self.cfg.drafts, &self.draft_selection.draft_id);
    }

    /// ctrl+s: the task as a kept draft (0 cleanup by age), the form empty for the next one. The
    /// drafts row loads it later.
    pub(super) fn save_draft(&mut self) {
        let mut draft = self.draft();
        if draft.is_empty() {
            return self.toast("0 title, 0 prompt: nothing to save", true);
        }

        draft.kept = true;

        if let Err(error) = drafts::save(&self.cfg.drafts, &draft) {
            return self.toast(format!("draft not saved: {error}"), true);
        }

        let name = draft.name();

        // a new id first: clear_task drops the draft of the id on screen
        self.draft_selection.draft_id = drafts::new_id();
        self.clear_task();
        self.draft_selection.drafts = drafts::load(&self.cfg.drafts, &self.draft_selection.draft_id);
        self.toast(format!("draft saved: {name} · drafts row: load it"), false);
    }

    /// The thread started: the new task form empty again (defaults), with a draft id of its own.
    pub(crate) fn clear_task(&mut self) {
        self.drop_draft();
        self.compose.title.set_text("");
        self.compose.prompt.set_text("");
        self.note_list.selected.clear();
        self.compose.files.clear();
        self.compose.attachments = None;
        self.compose.carry.clear();
        self.compose.target = None;
        self.repository.checkout = true;
        self.repository.stash = false;
        self.issues.menu = None;
        self.issues.pick = None;
        self.task_access = super::app_state::TaskAccessState::default();
        self.task_space.reset();
        self.flow_selection.agent_flows.clear();
        self.flow_selection.flow_switch = None;
        self.compose.sidebar.device = None;
        self.compose.sidebar.agent_filter.clear();

        self.repository.where_i = if self.cfg.branch.is_some() {
            self.repository
                .wheres
                .iter()
                .position(|choice| *choice == Where::NewWorktree)
                .unwrap_or(0)
        } else {
            0
        };

        self.compose.start = super::start_keys::StartSection::default();
        self.compose.simple = self.compose.short;
        self.pick_last_agents();

        let home = PathBuf::from(std::env::var("HOME").unwrap_or_default());

        self.compose.paster = Paster::new(
            home.join(".cache/codehead/paste")
                .join(format!("new-{}", (crate::engine::now_ms() / 1000))),
        )
        .whole();
        self.draft_selection.draft_id = drafts::new_id();
        self.draft_selection.draft_kept = false;
        self.draft_selection.draft_author.clear();
        self.draft_selection.draft_saved = self.draft().content();
        self.compose.field = Field::Prompt;
    }

    /// "n" of the menu: the form empty, also in a draft. The task on screen stays a draft (its
    /// file: written by backup), listed in "view drafts (n)".
    pub(super) fn new_task(&mut self) {
        self.backup();

        // a new id first: clear_task drops the draft of the id on screen
        self.draft_selection.draft_id = drafts::new_id();
        self.clear_task();
        self.draft_selection.drafts = drafts::load(&self.cfg.drafts, &self.draft_selection.draft_id);
    }

    /// The button of the drafts row under the cursor: "view drafts" only with 1+ drafts.
    /// The drafts row's button in focus: 0 view drafts (1+ drafts), 1 save as draft, 2 files.
    pub(super) fn draft_btn(&self) -> usize {
        let button = self.draft_selection.draft_btn.min(2);

        if self.draft_selection.drafts.is_empty() {
            button.max(1)
        } else {
            button
        }
    }

    pub(super) fn open_drafts(&mut self) {
        self.draft_selection.drafts = drafts::load(&self.cfg.drafts, &self.draft_selection.draft_id);

        if self.draft_selection.drafts.is_empty() {
            self.compose.field = Field::Prompt;
            return;
        }

        // every repo, the latest (last) row current
        self.draft_selection.drafts_repo.i = 0;
        self.draft_selection.drafts_menu = Some((self.draft_selection.drafts.len() - 1, 0));
    }

    /// Draft I into the task screen. The task on screen stays a draft of its own (its file is
    /// written already); the loaded draft's file is the task's file from now on.
    pub(super) fn load_draft(&mut self, i: usize) {
        self.draft_selection.drafts_menu = None;

        let Some(draft) = self.draft_selection.drafts.get(i).cloned() else {
            return;
        };

        let same_repo = self.draft_repo(&draft.repo);

        self.draft_selection.draft_id.clone_from(&draft.id);
        self.draft_selection.draft_kept = draft.kept;
        self.draft_selection.draft_author.clone_from(&draft.author);
        self.compose.title.set_text(&draft.title);
        self.compose.prompt.set_text(&draft.prompt);
        self.note_list.selected = draft
            .notes
            .iter()
            .filter(|note| self.note_list.notes.files.contains(note))
            .cloned()
            .collect();
        self.compose.start = super::start_keys::StartSection::default();

        if !draft.picks.is_empty() {
            self.set_picks(draft.picks.clone(), |app, name| app.agent_named(name).is_some());
        }

        self.flow_selection.agent_flows = draft
            .flows
            .iter()
            .map(|(agent, slug, step)| (agent.clone(), (slug.clone(), *step)))
            .collect();
        self.compose.sidebar.device.clone_from(&draft.device);
        self.issues.pick = draft.issue.clone().filter(|_| same_repo);
        self.draft_place(&draft, same_repo);
        self.repository.checkout = draft.checkout;
        self.repository.stash = draft.stash;
        self.task_access.own = draft.access.clone();
        self.compose.target = None;
        self.compose.files = draft
            .files
            .iter()
            .map(|(marker, path)| (marker.clone(), PathBuf::from(path)))
            .collect();

        // new pastes: numbers after the draft's markers
        for (marker, _) in &self.compose.files {
            self.compose.paster.seen(marker);
        }

        self.compose.carry = draft
            .carry
            .iter()
            .filter_map(|(thread, path, title)| match thread {
                Some(id) => claude::of_thread(id, title),
                None => claude::from_transcript(std::path::Path::new(path)),
            })
            .collect();
        self.compose.field = Field::Prompt;
        self.draft_selection.draft_saved = self.draft().content();
        self.draft_selection.drafts = drafts::load(&self.cfg.drafts, &self.draft_selection.draft_id);

        let gone = if same_repo {
            String::new()
        } else {
            format!(" · its repo {} is gone: pick one", draft.place)
        };

        self.toast(format!("draft loaded: {}{gone}", draft.name()), !same_repo);
    }

    /// The form on REPO, the draft's. False: it is gone (the repo on screen stays).
    fn draft_repo(&mut self, repo: &str) -> bool {
        if !repo.is_empty() {
            self.use_default_repo(std::path::Path::new(repo));
        }

        repo.is_empty() || self.cfg.repo.as_deref() == Some(std::path::Path::new(repo))
    }

    /// DRAFT's branch and space: the ones of its own repo only (SAME).
    fn draft_place(&mut self, draft: &Draft, same: bool) {
        self.task_space.reset();
        self.sync_task_space();

        if !same {
            return;
        }

        if let Some(space) = &draft.space {
            self.task_space.pick(space);
        }

        let wheres = &mut self.repository.wheres;
        let at = wheres
            .iter()
            .position(|choice| format!("{choice:?}") == draft.place_choice);

        // the branches of a repo just opened are still read (`where_reads`): the pick waits there
        let branch = draft
            .place_choice
            .strip_prefix("Branch(\"")
            .and_then(|rest| rest.strip_suffix("\")"))
            .filter(|_| at.is_none() && self.repository.where_reads.pending() > 0);

        if let Some(branch) = branch {
            wheres.push(Where::Branch(branch.to_string()));
        }

        if let Some(at) = at.or(branch.map(|_| wheres.len() - 1)) {
            self.repository.where_i = at;
        }
    }
}
