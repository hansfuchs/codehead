use super::repo_defaults::{flow_default_set, set_last_agents};
use super::{App, Outcome, claude};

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

    /// Thread message: line 1 = the thread title, the notes to read, the Claude Code context, then the
    /// prompt. 0 title: the prompt comes first (its 1st line: the title), 0 line twice.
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

    /// The start: the picks and their flows are the repo's next defaults.
    pub(super) fn start_agents(&mut self, target: super::Target) {
        let agents: Vec<String> = self.task_agents().iter().map(|agent| agent.name.clone()).collect();

        // each agent's flow (its start step); the lead's: the repo's next default
        let flows: Vec<(String, String, usize)> = agents
            .iter()
            .map(|agent| (agent.clone(), self.flow_of(agent)))
            .filter(|(_, (slug, _))| !slug.is_empty())
            .map(|(agent, (slug, step))| (agent, slug, step))
            .collect();

        if let Some(lead) = agents.first()
            && let Some((_, slug, _)) = flows.iter().find(|(agent, _, _)| agent == lead)
        {
            flow_default_set(&self.flow_key(), slug);
        }

        set_last_agents(&self.flow_key(), &agents);

        let outside = self
            .unsandboxed_agents()
            .into_iter()
            .filter(|agent| self.allowed(agent))
            .collect();
        let title_set = !self.compose.title.text().trim().is_empty();

        self.outcome = Some(Outcome::New(Box::new(super::NewThread {
            message: self.message(),
            target,
            agents,
            clone: self.clone_first(),
            flows,
            title_set,
            access: self.task_access.own.clone(),
            issue: self.issues.pick.clone(),
            device: self
                .compose
                .sidebar
                .device
                .as_deref()
                .and_then(crate::infra::sandbox::Tier::parse),
            space: self.thread_space(),
            outside,
        })));
    }
}
