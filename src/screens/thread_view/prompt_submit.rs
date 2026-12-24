use super::pending::Pending;
use super::{Duration, Pane, Pasted, Path, TextArea, View, chat, json, store};
use std::fmt::Write;

impl View {
    /// `enter` in an empty prompt: the agent whose turn broke gets its message again, or goes on where it stopped.
    fn retry(&mut self) {
        let Some(agent) = self.thread.retry_agent().map(String::from) else {
            return;
        };

        let text = self
            .thread
            .unanswered(&agent)
            .map_or_else(|| format!("@{agent} continue"), String::from);

        self.stream.go_live();
        self.send_prompt(&text);
    }

    pub(super) fn submit(&mut self) {
        let mut text = crate::ui::textarea::without_empty_items(&self.prompt.input.text()).to_string();

        if text.trim().is_empty() {
            self.retry();
            return;
        }

        // shell mode: `!command` runs here, 0 message
        if let Some(cmd) = text.strip_prefix('!') {
            submit_shell(self, cmd);
            return;
        }

        // `#name` of a shortcut: its text
        text = crate::domain::shortcuts::expand(&text);

        text = with_view_context(self, text);
        text = self.with_attachments(text);

        // `>sub task`: a sub-thread does the task, this thread waits
        if let Some(task) = crate::features::activity_rows::subthreads::task_of(&text) {
            submit_subtask(self, task);
            return;
        }

        // `>split task`: the agent plans read-only workers, runs them, writes alone
        if let Some(task) = crate::domain::workers::split_task(&text) {
            text = crate::domain::workers::split_prompt(&task);
        }

        self.prompt.attachments.clear();
        self.prompt.input.set_text("");
        self.prompt.hist_at = None;
        self.stream.go_live();
        let replacing = self
            .prompt
            .replace
            .take()
            .filter(|(new, old)| text.contains(&format!("@{new}{}", crate::ui::mention::replaces_note(old))))
            .filter(|(_, old)| self.agents.members.contains(old));

        // the `(replaces @old)` note: for the owner only
        let text = crate::ui::mention::strip_replaces(&text);

        if let Some((new, old)) = replacing {
            self.replace_or_queue(new, old, text);
            return;
        }

        self.send_prompt(&text);
    }

    /// TEXT with the paths of the pasted texts and images it names.
    pub(super) fn with_attachments(&self, text: String) -> String {
        let files: Vec<String> = self
            .prompt
            .attachments
            .iter()
            .filter(|(marker, _)| text.contains(marker.as_str()))
            .map(|(marker, path)| format!("- {marker}: {}", path.display()))
            .collect();
        if files.is_empty() {
            return text;
        }

        format!("{text}\n\n{}\n{}", chat::ATTACHMENTS, files.join("\n"))
    }

    /// An owner message: TEXT to its @names, else to the agents of the owner's last message.
    pub(super) fn send_prompt(&mut self, text: &str) {
        // @name of any agent: the host routes (and brings a new one in); else the default
        let named = named_prompt_agents(self, text);

        self.send_to(text, named);
    }

    /// An owner message: TEXT to NAMED (0: the agents of the owner's last message).
    pub(super) fn send_to(&mut self, text: &str, named: Vec<String>) {
        self.bring_front(&named);
        self.stream.dirty = true;

        let to = if named.is_empty() {
            self.default_to()
        } else {
            named.clone()
        };

        self.hint_cold_cache(&to);

        // the owner's shell commands since the last message: to the agents along
        let commands = std::mem::take(&mut self.shell_state.shell_ctx);

        let context = if commands.is_empty() {
            String::new()
        } else {
            format!(
                "[codehead: the owner ran these shell commands since the last message]\n\n{}",
                commands.join("\n\n")
            )
        };

        let reply_to = self.agents.reply_to.take();

        self.prompt.pending.push(Pending {
            context: commands,
            reply_to: reply_to.clone(),
            ..Pending::new(text)
        });

        // a message while a sequence waits: to that sequence's agent (+ the @named ones)
        if let Some(agent) = reply_to {
            let to = super::gate::wait_recipients(named, agent);

            self.host(
                "send",
                json!({"op": "prompt", "text": text, "to": to, "context": context}),
            );
        } else if named.is_empty() {
            self.host(
                "send",
                json!({"op": "prompt", "text": text, "to": self.default_to(), "context": context}),
            );
        } else {
            self.host(
                "send",
                json!({"op": "prompt", "text": text, "to": named, "context": context}),
            );
        }
    }

    /// `>sub TASK`: a new thread in this checkout, 0 history. This host holds its agents' messages until the sub ends.
    pub(super) fn start_sub(&mut self, task: String) {
        let Some(main) = store::load(&self.id) else { return };
        let named = named_prompt_agents(self, &task);
        let agents = if named.is_empty() { self.default_to() } else { named };

        if agents.is_empty() {
            self.toast(">sub: 0 agent · @name one".to_string());
            return;
        }

        let first: String = task
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or_default()
            .trim()
            .to_string();
        let title: String = first.chars().take(60).collect();
        let mut thread = store::Thread::new(&title, &task, Path::new(&main.dir), agents.clone());

        thread.worktree.clone_from(&main.worktree);
        thread.branch.clone_from(&main.branch);
        thread.port = main.port;

        // same checkout, same sandbox: the owner's access of the main thread
        thread.access.clone_from(&main.access);
        thread.of = Some(main.id.clone());
        thread.space.clone_from(&main.space);

        if let Err(error) = thread.save() {
            self.toast(format!(">sub: {error}"));
            return;
        }

        let who = format!("@{}", agents.join(" @"));

        self.host(
            "sub_start",
            json!({"op": "sub_start", "id": thread.id, "title": title, "text": format!("{who} · {first}")}),
        );
        self.subthreads
            .started(crate::features::activity_rows::subthreads::Kid {
                id: thread.id.clone(),
                title: title.clone(),
                agents: agents.clone(),
                start: thread.created,
                busy: false,
                asking: false,
                watches: 0,
                steps: Vec::new(),
            });
        let context = format!(
            "[codehead: you run in a sub-thread of the thread “{}”: the same checkout ({}), 0 history of it. The message below is your whole task. Do it, then end with your result as your last message: the thread waits for you; it gets that message.]",
            main.title.lines().next().unwrap_or_default(),
            main.work_dir().display()
        );

        // its host starts in the background: the view never waits for a harness (tests: 0 host)
        let id = thread.id.clone();

        if !cfg!(test) {
            spawn_sub_host(id, agents, task, context);
        }

        self.toast(format!("sub-thread “{title}” started · {who}"));
    }

    /// Stop sub-thread KID: its host ends, its end reported as stopped, the thread deleted.
    pub(super) fn stop_sub(&mut self, kid: &str) {
        let (title, agent) = self
            .subthreads
            .kids
            .iter()
            .find(|sub| sub.id == kid)
            .map_or_default(|sub| (sub.title.clone(), sub.agents.first().cloned().unwrap_or_default()));

        self.host("sub_done", json!({"op": "sub_done", "id": kid, "title": title, "agent": agent, "state": "stopped", "text": "stopped by the owner"}));

        // its host stops (2 s max), then its records go: off the UI thread
        let kid_id = kid.to_string();

        let gone = move || {
            let _ = crate::engine::client::send_within(&kid_id, &json!({"op": "stop"}), Duration::from_secs(2));

            crate::domain::threads::drop_leftovers(&kid_id);
            let _ = store::delete(&kid_id);
        };

        if cfg!(test) {
            gone();
        } else {
            std::thread::spawn(gone);
        }

        self.subthreads.gone(kid);
        self.toast(format!("sub-thread “{title}” stopped"));
    }

    /// Lost subagent I: its master picks up its work, as a message of the owner to the master.
    pub(super) fn pick_up(&mut self, i: usize) {
        let Some(subagent) = self.thread.subs.get(i).cloned() else {
            return;
        };

        let mut text = format!(
            "@{} your subagent “{}” ended without a report ({}). Pick up its work from its context.",
            subagent.master,
            subagent.description,
            subagent.result.lines().next().unwrap_or("lost")
        );

        if !subagent.transcript.is_empty() {
            let _ = write!(
                text,
                " Its transcript: `{}` (its last steps show where it stopped).",
                subagent.transcript
            );
        }

        if !subagent.prompt.trim().is_empty() {
            let quoted = quote_lines(subagent.prompt.trim());
            let _ = write!(text, "\n\nIts task was:\n\n{quoted}");
        }

        text.push_str("\nFinish the task yourself, or start a new subagent with this context.");
        self.prompt.pending.push(Pending::new(&text));
        self.stream.dirty = true;
        self.host("send", json!({"op": "prompt", "text": text, "to": [subagent.master]}));
        self.toast(format!("{} picks up “{}”", subagent.master, subagent.description));
    }

    pub(super) fn paste(&mut self, text: &str) {
        if let Some(list) = self.threads_overlay.open_list() {
            list.paste(text);
            return;
        }

        // 0 editor runs, the prompt is hidden: the text goes nowhere
        if self.paste_input(text) || self.paste_code(text) || self.chat_idle() {
            return;
        }

        let pasted = self.prompt.paster.paste(text);

        self.prompt_paste(pasted);
    }

    /// TEXT into the input of the search, the shell's dir or a pane, if 1 has the keys. False: none.
    fn paste_input(&mut self, text: &str) -> bool {
        if self.find.open && self.find.focus {
            self.find.input.paste(text);
            return true;
        }

        if let Some(input) = self.shell_state.cwd_edit.as_mut() {
            input.paste(text);
            return true;
        }

        if self.panes.prompt_focus {
            return false;
        }

        match self.panes.pane {
            Pane::Changes => self.panes.changes.paste(text),
            Pane::Files => self.panes.files.paste(text),
            Pane::Merge => self.merge_state.merge.paste(text),
            Pane::Code | Pane::Chat => false,
        }
    }

    pub(super) fn prompt_paste(&mut self, pasted: Pasted) {
        match pasted {
            Pasted::Text(text) => self.prompt_edit().paste(&text),
            Pasted::File { path, marker } => {
                self.prompt_edit().insert(&marker);
                self.prompt.attachments.push((marker, path));
            }
            Pasted::Nothing => self.toast("clipboard: 0 image, 0 text"),
        }
    }

    /// The prompt's text, for a change that comes from no key: a message of the history is the draft from here on.
    pub(super) fn prompt_edit(&mut self) -> &mut TextArea {
        self.prompt.hist_at = None;
        self.shell_state.shell_at = None;

        &mut self.prompt.input
    }

    pub(super) fn history_step(&mut self, up: bool) {
        if self.prompt.history.is_empty() {
            return;
        }

        let at = match (self.prompt.hist_at, up) {
            (None, true) => {
                self.prompt.draft = self.prompt.input.text();
                Some(self.prompt.history.len() - 1)
            }
            (None, false) => return,
            (Some(0), true) => Some(0),
            (Some(i), true) => Some(i - 1),
            (Some(i), false) if i + 1 < self.prompt.history.len() => Some(i + 1),
            (Some(_), false) => None,
        };

        self.prompt.hist_at = at;
        let text = at.map_or_else(|| self.prompt.draft.clone(), |i| self.prompt.history[i].clone());

        self.prompt.input.load_text(&text);
    }
}

fn with_view_context(view: &mut View, mut text: String) -> String {
    // from the changes view: the selected lines and the picked comments go along (once)
    if view.panes.pane == Pane::Changes
        && let Some(context) = view.panes.changes.context()
    {
        text = format!("{text}\n\n{context}");
        view.panes.changes.took_context();
    }

    // from the merge tab: the pull request in view
    if view.panes.pane == Pane::Merge
        && let Some(context) = view.merge_state.merge.detail.context()
    {
        text = format!("{text}\n\n{context}");
    }

    text
}

fn named_prompt_agents(view: &View, text: &str) -> Vec<String> {
    let names: Vec<String> = view
        .agents
        .names
        .iter()
        .map(|(name, _)| name.clone())
        .chain(view.agents.members.iter().cloned())
        .collect();

    crate::engine::host::mentions(text, &names)
}

fn submit_shell(view: &mut View, cmd: &str) {
    let cmd = cmd.trim().to_string();
    if cmd.is_empty() {
        return;
    }

    view.prompt.input.set_text("");
    view.prompt.hist_at = None;
    view.shell_state.shell_at = None;
    view.stream.go_live();
    view.run_shell(cmd);
}
fn submit_subtask(view: &mut View, task: String) {
    if task.is_empty() {
        view.toast(">sub: the task goes after it (@agent, #shortcut, any text)".to_string());
        return;
    }

    view.prompt.attachments.clear();
    view.prompt.input.set_text("");
    view.prompt.hist_at = None;
    view.stream.go_live();
    view.start_sub(task);
}
fn spawn_sub_host(id: String, agents: Vec<String>, task: String, context: String) {
    std::thread::spawn(move || {
        let _ = crate::engine::client::call(
            &id,
            &json!({"op": "prompt", "to": agents, "text": task, "context": context}),
        );
    });
}

fn quote_lines(text: &str) -> String {
    let mut quoted = String::new();

    for line in text.lines() {
        let _ = writeln!(quoted, "> {line}");
    }

    quoted
}
