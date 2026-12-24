use super::{App, Field, Outcome, claude, sequence_default_set};

impl App {
    /// The thread's title: the title field, else the prompt's 1st line (max. 80 chars).
    pub(super) fn task_title(&self) -> String {
        let title = self.compose.title.text().trim().to_string();
        if !title.is_empty() {
            return title;
        }

        let line = self
            .compose
            .prompt
            .text()
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or_default()
            .to_string();

        if line.chars().count() > 80 {
            line.chars().take(79).collect::<String>() + "…"
        } else {
            line
        }
    }

    /// Thread message: title, notes to read, Claude Code context, prompt. 0 title: the prompt first, 0 line twice.
    pub(crate) fn message(&self) -> String {
        let derived = self.compose.title.text().trim().is_empty();

        // `#name` of a shortcut: its text
        let text = crate::domain::shortcuts::expand(&self.compose.prompt.text());
        let prompt = crate::ui::textarea::without_empty_items(&text);
        let mut parts = Vec::new();

        if derived {
            parts.push(crate::infra::config::expand_aliases(prompt.trim()));
        } else {
            parts.push(self.compose.title.text().trim().to_string());
        }

        if !self.note_list.selected.is_empty() {
            let list: Vec<String> = self
                .note_list
                .selected
                .iter()
                .map(|note| format!("- {}", self.note_list.notes.abs(note).display()))
                .collect();

            parts.push(format!("Read these notes first:\n{}", list.join("\n")));
        }

        parts.extend(self.compose.carry.iter().map(claude::context));

        if !derived && !prompt.trim().is_empty() {
            parts.push(crate::infra::config::expand_aliases(prompt.trim_end()));
        }

        parts.extend(self.place_message());

        // pasted images, long texts: their markers in the prompt, the files here
        let files: Vec<String> = self
            .compose
            .files
            .iter()
            .filter(|(marker, _)| prompt.contains(marker.as_str()))
            .map(|(marker, path)| format!("- {marker}: {}", path.display()))
            .collect();

        if !files.is_empty() {
            parts.push(format!("Attachments (read these files):\n{}", files.join("\n")));
        }

        parts.join("\n\n")
    }

    /// The task's threads start; before: the question about the editor's unsaved edits.
    pub(super) fn start(&mut self) {
        if self.start_ready() && !self.asks_unsaved() {
            self.start_now();
        }
    }

    /// The picked agents the thread starts with (the 1st leads), in card order: 0 agent of another space.
    pub(super) fn starting_agents(&self) -> Vec<String> {
        let space = self.thread_space();

        self.agent_list
            .agents
            .iter()
            .filter(|agent| self.compose.picks.contains(&agent.name))
            .filter(|agent| crate::domain::spaces::meet(agent.space.as_deref(), space.as_deref()))
            .map(|agent| agent.name.clone())
            .collect()
    }

    /// Picked agent NAME's place in the start: 0 leads. A pick of another space comes after them.
    pub(super) fn start_order(&self, name: &str) -> Option<usize> {
        let picked = self.compose.picks.iter().any(|pick| pick == name);

        picked.then(|| {
            let agents = self.starting_agents();

            agents.iter().position(|agent| agent == name).unwrap_or(agents.len())
        })
    }

    /// The task has all it needs; else its field with the keys and a toast.
    fn start_ready(&mut self) -> bool {
        // the title: optional (the prompt's 1st line); a prompt or a title: required
        if self.task_title().is_empty() {
            self.compose.field = Field::Prompt;
            self.toast("type the task first", true);
            return false;
        }

        if let Err(error) = self.space_ready() {
            self.compose.field = Field::Space;
            self.toast(error, true);
            return false;
        }

        match self.target() {
            Ok(_) if self.starting_agents().is_empty() => {
                self.compose.field = Field::Agents;
                self.toast("pick an agent (space)", true);
                false
            }
            Ok(_) => true,
            Err(error) => {
                self.read_where();
                let form = self.form_shown();

                self.compose.field = [Field::Title, Field::Prompt][usize::from(form)];
                self.toast(error, true);
                false
            }
        }
    }

    pub(super) fn start_now(&mut self) {
        let Ok(target) = self.target() else { return };

        let adopted = if self.cfg.dry { Ok(()) } else { self.space_adopt() };

        match adopted {
            Ok(()) => start_agents(self, target),
            Err(error) => {
                self.compose.field = Field::Space;
                self.toast(error, true);
            }
        }
    }
}

fn start_agents(app: &mut App, target: super::Target) {
    let agents = app.starting_agents();

    // each agent's sequence (its start step); the lead's: the repo's next default
    let sequences: Vec<(String, String, usize)> = agents
        .iter()
        .map(|agent| (agent.clone(), app.sequence_of(agent)))
        .filter(|(_, (slug, _))| !slug.is_empty())
        .map(|(agent, (slug, step))| (agent, slug, step))
        .collect();

    if !app.cfg.dry
        && let Some(lead) = agents.first()
        && let Some((_, slug, _)) = sequences.iter().find(|(agent, _, _)| agent == lead)
    {
        sequence_default_set(&app.sequence_key(), slug);
    }

    let title_set = !app.compose.title.text().trim().is_empty();

    app.outcome = Some(Outcome::New {
        message: app.message(),
        target,
        agents,
        clone: app.clone_first(),
        sequences,
        title_set,
        access: Box::new(app.task_access.own.clone()),
        // a start that fails keeps the form, its issue too: `clear_task` drops it
        issue: app.issues.pick.clone().map(Box::new),
        device: app.start_device().map(Box::new),
        space: app.thread_space(),
    });
}
