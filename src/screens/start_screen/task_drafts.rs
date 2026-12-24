use crate::features::code::Place;

use super::{App, Draft, Field, Paster, PathBuf, claude, drafts};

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
            code: self
                .code_form
                .place
                .clone()
                .map(|place| (place.file, place.first, place.last, place.text)),
        }
    }

    /// After every key, paste, click: the task to its draft file, if it changed. 0 title and 0 prompt: 0 file.
    /// False: the task is not on disk.
    pub(super) fn backup(&mut self) -> bool {
        if self.cfg.copy_mode || self.outcome.is_some() {
            return true;
        }

        let draft = self.draft();
        let content = draft.content();
        if content == self.draft_selection.draft_saved {
            return true;
        }

        if draft.is_empty() {
            drafts::remove(&self.cfg.drafts, &self.draft_selection.draft_id);
        } else if let Err(error) = drafts::save(&self.cfg.drafts, &draft) {
            self.draft_failed(error);
            return false;
        }

        self.draft_selection.draft_error = None;
        self.draft_selection.draft_saved = content;

        true
    }

    /// A draft that is not on disk: the same error shows once, not at each key.
    fn draft_failed(&mut self, error: String) {
        if self.draft_selection.draft_error.as_ref() != Some(&error) {
            self.toast(format!("draft not saved: {error}"), true);
            self.draft_selection.draft_error = Some(error);
        }
    }

    /// The task on screen to disk before something replaces it: its error shows each time. False: it stays on screen.
    fn backup_now(&mut self) -> bool {
        self.draft_selection.draft_error = None;
        self.backup()
    }

    /// The task on screen stays a draft of its own, the form goes on with a new id. False: the write failed.
    pub(super) fn keep_draft(&mut self) -> bool {
        if self.draft().is_empty() {
            return true;
        }

        if !self.backup_now() {
            return false;
        }

        self.draft_selection.draft_id = drafts::new_id();
        self.draft_selection.draft_kept = false;
        self.draft_selection.draft_author.clear();
        self.draft_selection.drafts = drafts::load(&self.cfg.drafts, &self.draft_selection.draft_id);

        true
    }

    /// The thread started: its draft goes.
    pub(crate) fn drop_draft(&self) {
        drafts::remove(&self.cfg.drafts, &self.draft_selection.draft_id);
    }

    /// ctrl+s: the task as a kept draft (0 cleanup by age), the form empty for the next one.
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
        self.code_form.place = None;
        self.repository.checkout = true;
        self.repository.stash = false;
        self.issues.menu = None;
        self.issues.pick = None;
        self.task_access = super::app_state::TaskAccessState::default();

        self.repository.where_i = 0;

        // `-b` is for the 1st task
        self.cfg.branch = None;
        self.compose.sidebar.device = None;
        self.sequence_selection.agent_sequences.clear();
        self.sequence_selection.sequence_switch = None;
        self.draft_selection.place_wanted = None;
        self.read_where();

        self.compose.picks = super::state_initialization::first_picks(&self.cfg.picks, &self.agent_list.agents);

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

    /// "n" of the menu: empties the form. The task on screen stays a draft, its file is written already (`backup`).
    /// False: the write failed, the task stays on screen.
    pub(super) fn new_task(&mut self) -> bool {
        if !self.backup_now() {
            return false;
        }

        // a new id first: clear_task drops the draft of the id on screen
        self.draft_selection.draft_id = drafts::new_id();
        self.clear_task();
        self.draft_selection.drafts = drafts::load(&self.cfg.drafts, &self.draft_selection.draft_id);
        true
    }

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
        self.draft_selection.draft_armed = None;
        self.draft_selection.drafts_repo.i = 0;
        self.draft_selection.drafts_menu = Some((self.draft_selection.drafts.len() - 1, 0));
    }

    /// Draft I into the task screen, its file is the task's from now on. The task on screen stays a draft of its own.
    pub(super) fn load_draft(&mut self, i: usize) {
        self.draft_selection.drafts_menu = None;

        let Some(draft) = self.draft_selection.drafts.get(i).cloned() else {
            return;
        };

        if !self.backup_now() {
            return;
        }

        self.draft_selection.draft_id = if open_elsewhere(&draft) {
            drafts::new_id()
        } else {
            draft.id.clone()
        };

        self.draft_selection.draft_kept = draft.kept;
        self.draft_selection.draft_author.clone_from(&draft.author);
        self.compose.title.set_text(&draft.title);
        self.compose.prompt.set_text(&draft.prompt);
        self.note_list.selected = draft
            .notes
            .iter()
            .filter(|note| !self.cfg.notes.exists() || self.note_list.notes.abs(note).exists())
            .cloned()
            .collect();
        self.issues.pick = None;

        let missing = self.load_repo(&draft).or(self.load_choices(&draft));

        self.load_attached(&draft);
        self.compose.target = None;
        self.compose.field = Field::Prompt;
        self.draft_selection.draft_saved = self.draft().content();
        self.draft_selection.drafts = drafts::load(&self.cfg.drafts, &self.draft_selection.draft_id);

        match missing {
            Some(text) => self.toast(text, true),
            None => self.toast(format!("draft loaded: {}", draft.name()), false),
        }
    }

    /// DRAFT's repo becomes the task's. What is missing of it: the toast's text.
    fn load_repo(&mut self, draft: &drafts::Draft) -> Option<String> {
        let current = self.draft();
        if draft.repo == current.repo && (!draft.repo.is_empty() || draft.place == current.place) {
            return None;
        }

        let path = PathBuf::from(&draft.repo);
        let clone = self
            .repository
            .repos
            .iter()
            .find(|repo| repo.path == path && !path.exists())
            .and_then(|repo| repo.url.clone());
        if draft.repo.is_empty() || (clone.is_none() && !path.exists()) {
            return Some(format!("the draft is from {}: check the repo", draft.place));
        }

        self.set_repo(super::repo_pick::Entry {
            name: draft.place.clone(),
            path,
            git: true,
            clone,
        });

        None
    }

    /// DRAFT's agents, checkout, access. A place that is gone: the toast's text.
    fn load_choices(&mut self, draft: &drafts::Draft) -> Option<String> {
        let picks: Vec<String> = draft
            .picks
            .iter()
            .filter(|pick| self.agent_list.agents.iter().any(|agent| &agent.name == *pick))
            .cloned()
            .collect();

        if !picks.is_empty() {
            self.compose.picks = picks;
        }

        self.repository.checkout = draft.checkout;
        self.repository.stash = draft.stash;
        self.task_access.own = draft.access.clone();
        self.cfg.branch = None;
        self.draft_selection.place_wanted = Some(draft.place_choice.clone()).filter(|place| !place.is_empty());

        let missing = self.take_place();
        let reading = self
            .cfg
            .repo
            .as_ref()
            .is_some_and(|repo| self.repository.where_reads.reads(repo));
        if missing.is_some() && reading {
            // the branches are not all here yet: `tick` looks again
            return None;
        }

        self.draft_selection.place_wanted = None;

        missing
    }

    /// The where row on the loaded draft's place. Not in the list: the default, and the toast's text.
    pub(super) fn take_place(&mut self) -> Option<String> {
        let wanted = self.draft_selection.place_wanted.as_ref()?;
        let found = self
            .repository
            .wheres
            .iter()
            .position(|choice| format!("{choice:?}") == *wanted);

        self.repository.where_i = found.unwrap_or(0);

        found.is_none().then(|| {
            let branch = wanted.trim_start_matches("Branch(\"").trim_end_matches("\")");

            format!("the draft's place is gone: {branch}. Check where the thread works")
        })
    }

    /// DRAFT's lines of the editor, files, sessions.
    fn load_attached(&mut self, draft: &drafts::Draft) {
        self.code_form.place = draft.code.clone().map(|(file, first, last, text)| Place {
            file,
            first,
            last,
            text,
        });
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
    }
}

/// Another running codehead has DRAFT open (its id names the process): both would write 1 file.
fn open_elsewhere(draft: &Draft) -> bool {
    let owner = draft.id.split('-').nth(1).and_then(|pid| pid.parse::<u32>().ok());

    !draft.kept && owner.is_some_and(|pid| pid != std::process::id() && crate::infra::process_environ::alive(pid))
}
