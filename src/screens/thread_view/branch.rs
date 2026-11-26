use super::{Duration, Exit, Handoff, Msg, View, store};
use std::fmt::Write;

impl View {
    /// `> branch`: a copy of the thread, its view next.
    pub(super) fn branch(&mut self) -> bool {
        if !self.thread.busy.is_empty() {
            self.toast("branch: wait for the turn to end");
            return false;
        }

        if self.forking.is_some() {
            self.toast("branch: on its way");
            return false;
        }

        let (tx, rx) = crate::infra::bus::channel();
        let id = self.id.clone();

        let copy = move || {
            let _ = tx.send(store::fork(&id));
        };

        self.forking = Some(rx);

        // tests: at once
        if cfg!(test) {
            copy();
            return self.fork_due();
        }

        self.toast(branch_toast(&self.thread_agents()));
        std::thread::spawn(copy);

        false
    }

    /// The agents on this thread with their harness.
    fn thread_agents(&self) -> Vec<(String, String)> {
        let members = store::load(&self.id).map_or_default(|thread| thread.agents);

        members
            .into_iter()
            .map(|name| {
                let harness = crate::engine::roster::get(&name).map_or_default(|profile| profile.harness);

                (name, harness)
            })
            .collect()
    }

    /// The `>branch` copy is done: true → the view opens it (EXIT).
    pub(super) fn fork_due(&mut self) -> bool {
        let Some(rx) = &self.forking else { return false };
        let Ok(result) = rx.try_recv() else { return false };

        self.forking = None;

        match result {
            Ok(thread) => {
                self.exit = Exit::Open {
                    id: thread.id.clone(),
                    dir: thread.work_dir(),
                    title: thread.title.clone(),
                    note: format!("branched from {}", &self.id[..self.id.len().min(12)]),
                };
                true
            }
            Err(error) => {
                self.toast(format!("branch: {error}"));
                false
            }
        }
    }

    /// `>reload`: the idle sessions of the thread's agents end; each agent's next message starts
    /// a new harness process (resumed: the conversation stays) with the MCP servers and settings
    /// of now. A busy agent: after its turn.
    /// The token report into the thread's log as a shell block: the owner sees it, the agents
    /// never get it (0 tokens).
    pub(super) fn token_report(&mut self) {
        if cfg!(test) {
            return;
        }

        let (id, tx) = (self.id.clone(), self.tx.clone());

        // a long log reads for a while: off the UI thread
        std::thread::spawn(move || {
            let toast = log_token_report(&id).err().map(|error| format!("tokens: {error}"));

            let _ = toast.map(|text| tx.send(Msg::Toast(text)));
        });
    }
    pub(super) fn reload_sessions(&mut self) {
        let Some(thread) = store::load(&self.id) else { return };
        let (idle, busy): (Vec<String>, Vec<String>) = thread
            .agents
            .iter()
            .cloned()
            .partition(|agent| !self.thread.busy.contains(agent));
        let id = self.id.clone();

        // a host call per agent (5 s max each): off the UI thread, the result as a toast
        let run = move || {
            // 0 host: 0 session runs, the next message starts a new one anyway
            reload_idle_sessions(idle, &busy, &id)
        };

        if cfg!(test) {
            let toast = run();

            return self.toast(toast);
        }

        let tx = self.tx.clone();

        std::thread::spawn(move || {
            let _ = tx.send(Msg::Toast(run()));
        });
    }

    /// `> handoff`: the new thread opens at once; the side model writes its handoff document
    /// meanwhile (it lands in the new thread's prompt).
    pub(super) fn handoff(&mut self) {
        if !self.thread.busy.is_empty() {
            self.toast("handoff: wait for the turn to end");
            return;
        }

        // a side job: the cheapest Claude model (`harness.claude.side`)
        let model = crate::infra::config::side_model("claude").unwrap_or_else(|| "haiku".into());
        let started = store::load(&self.id)
            .ok_or_else(|| "thread gone".to_string())
            .and_then(|old| crate::domain::handoff::start_writing(&old, model));

        match started {
            Ok(thread) => {
                self.exit = Exit::Open {
                    id: thread.id.clone(),
                    dir: thread.work_dir(),
                    title: thread.title.clone(),
                    note: "handoff: the side model writes the document…".into(),
                };
                self.handoff = Handoff::HandedOff;
            }
            Err(error) => self.toast(format!("handoff: {error}")),
        }
    }

    /// `> handoff` ran: the new thread opens. True: the view ends.
    pub(super) fn handoff_due(&mut self) -> bool {
        self.handoff == Handoff::HandedOff
    }

    /// The handoff document of this thread: on its way (the prompt waits), in the prompt, or
    /// failed (a toast). True: it changed.
    pub(super) fn poll_handoff(&mut self) -> bool {
        if self.handoff != Handoff::Waiting {
            return false;
        }

        match crate::domain::handoff::writing(&self.id) {
            crate::domain::handoff::Writing::Busy => false,
            crate::domain::handoff::Writing::Failed(error) => {
                self.end_handoff_wait();
                self.toast(format!("handoff: {error} · write the next goal yourself"));
                true
            }
            crate::domain::handoff::Writing::Idle => {
                self.end_handoff_wait();
                self.take_handoff_draft();
                self.toast("handoff: edit the document, add the next goal, send");
                true
            }
        }
    }

    /// The handoff document before the text typed meanwhile.
    fn take_handoff_draft(&mut self) {
        let Some(draft) = crate::domain::handoff::take_draft(&self.id) else {
            return;
        };

        let typed = self.prompt.input.text();

        self.prompt.input.set_text(&format!("{draft}{typed}"));
        self.prompt.input.move_end();
        self.save_prompt();
    }

    /// The prompt waits for the handoff document of this thread (its placeholder says so).
    pub(super) fn start_handoff_wait(&mut self) {
        self.handoff = Handoff::Waiting;
        self.prompt.input.placeholder = HANDOFF_WAIT.into();
    }

    fn end_handoff_wait(&mut self) {
        self.handoff = Handoff::Idle;
        self.prompt.input.placeholder = super::prompt_state::PLACEHOLDER.into();
    }
}

const HANDOFF_WAIT: &str = "handoff: the side model writes the document… type the next goal meanwhile";

fn reload_idle_sessions(idle: Vec<String>, busy: &[String], id: &str) -> String {
    let done: Vec<String> = idle
        .into_iter()
        .filter(|agent| {
            crate::engine::client::send_within(
                id,
                &serde_json::json!({"op": "reload", "agent": agent}),
                Duration::from_secs(5),
            )
            .is_ok()
        })
        .collect();

    let mut toast = if done.is_empty() {
        "reload: 0 sessions ran · the next message starts new ones".to_string()
    } else {
        format!("reload: {} · the next message starts a new session", done.join(", "))
    };

    if !busy.is_empty() {
        let _ = write!(toast, " · mid-turn: {} (>reload after the turn)", busy.join(", "));
    }

    toast
}

fn log_token_report(id: &str) -> Result<(), String> {
    let output = crate::domain::token_report::of_thread(id).unwrap_or_else(|error| error);
    let event = store::Event::new(
        None,
        store::Kind::Shell {
            command: "codehead --tokens".into(),
            output,
            code: 0,
            dir: None,
        },
    );

    store::append(id, &event)
}

/// The toast of a branch of AGENTS ((name, harness)): an ACP agent forks 0 session (its branch
/// starts fresh, 0 history), Claude Code and Codex fork theirs.
fn branch_toast(agents: &[(String, String)]) -> String {
    let fresh: Vec<&str> = agents
        .iter()
        .filter(|(_, harness)| !matches!(harness.as_str(), "claude" | "codex"))
        .map(|(name, _)| name.as_str())
        .collect();

    if fresh.is_empty() {
        return "branch: copying the thread…".into();
    }

    format!(
        "branch: copying the thread… · {} start fresh (ACP: 0 session fork, 0 history)",
        fresh.join(", ")
    )
}

#[cfg(test)]
#[path = "thread_view_branch_toast_tests.rs"]
mod branch_toast_tests;
