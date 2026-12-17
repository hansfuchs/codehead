use super::{Instant, Pane, Value, View, store};
#[cfg(not(test))]
use super::{Msg, client};

impl View {
    /// New events of the log. True: some came.
    pub(super) fn read(&mut self) -> bool {
        let events = self.tail.read();
        if events.is_empty() {
            return false;
        }

        if let Some(early) = self.early.as_mut() {
            early.extend(events.iter().cloned());
        }

        let asks = self.thread.asks.first().map(|ask| ask.id.clone());
        let mut worktree = false;

        for event in &events {
            read_event(self, &mut worktree, event);
        }

        if worktree {
            self.worktree_landed();
        }

        self.place_flow_ask();

        if self.thread.asks.first().map(|ask| ask.id.clone()) != asks {
            self.sync_ask();
        }

        self.prompt.history = self.thread.sent();
        self.stream.dirty = true;

        true
    }

    /// The thread's work dir changed (the host made its worktree after the view opened): the
    /// shell, files, paths and changes views move there.
    pub(super) fn worktree_landed(&mut self) {
        let Some(dir) = store::load(&self.id)
            .map(|thread| thread.work_dir())
            .filter(|dir| dir.is_dir())
        else {
            return;
        };
        if dir == self.cwd {
            return;
        }

        // the process dir: shell runs, relative paths (tests: 1 process, 0 change)
        if !cfg!(test) {
            let _ = std::env::set_current_dir(&dir);
        }

        self.panes.files = crate::features::files::View::new(&self.id, &dir);
        self.prompt.paths = crate::ui::paths::Paths::new(&dir);
        self.prompt.command.cwd.clone_from(&dir);

        if self.shell_state.shell_cwd == self.cwd {
            self.shell_state.shell_cwd = dir.clone();
        }

        self.panes.code.dir = super::workspot::top(&dir);
        self.panes.code.blocked = None;
        self.cwd = dir;
        self.checkout_state.checkouts.clear();
        self.load_checkouts();
    }

    /// A new thread's host never came (its task not logged): the task waits in the prompt.
    pub(super) fn kickoff_failed(&mut self, task: &str) {
        let _ = store::update(&self.id, |thread| thread.kickoff = false);

        if self.prompt.input.text().trim().is_empty() {
            self.prompt.input.set_text(task);
            self.prompt.input.move_end();
            self.save_prompt();
        }

        self.toast("the thread's host did not start · the task waits in the prompt · ctrl+enter: send");
        self.stream.dirty = true;
    }

    /// The log's head is in: the stream again from the 1st event (head, then the tail so far).
    pub(super) fn take_head(&mut self, head: &[store::Event]) {
        let Some(early) = self.early.take() else { return };
        let mut thread = self.chain.new_chat();

        for event in head.iter().chain(&early) {
            thread.push(event);
        }

        let asks = self.thread.asks.first().map(|ask| ask.id.clone());
        let shift = thread.items.len().saturating_sub(self.thread.items.len());

        self.thread = thread;

        // the head in front: every item index moved, the search's texts again
        self.find.reset(shift);
        self.place_flow_ask();

        if self.thread.asks.first().map(|ask| ask.id.clone()) != asks {
            self.sync_ask();
        }

        self.prompt.history = self.thread.sent();
        self.stream.dirty = true;
        self.issue_note();
    }

    pub(super) fn toast(&mut self, toast: impl Into<String>) {
        self.toast = Some((toast.into(), Instant::now()));
    }

    /// COMMAND to the host, off the UI thread; the reply comes back as `Msg::Done(WHAT)`.
    pub(super) fn host(&self, what: &'static str, command: Value) {
        #[cfg(test)]
        {
            let _ = what;

            self.ops.borrow_mut().push(command);
        }

        #[cfg(not(test))]
        let (id, tx) = (self.id.clone(), self.tx.clone());

        #[cfg(not(test))]
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Done(what, client::call(&id, &command)));
        });
    }
}

fn read_event(view: &mut View, worktree: &mut bool, event: &store::Event) {
    view.thread.push(event);

    // the host made the thread's worktree: the view moves there
    if let store::Kind::ToolResult { id, ok: true, .. } = &event.kind
        && id == "worktree"
        && event.agent.as_deref() == Some("setup")
    {
        *worktree = true;
    }

    // the logged text (or the turn's end) replaces the live chunks of its agent
    if matches!(
        event.kind,
        store::Kind::Text { .. } | store::Kind::Tool { .. } | store::Kind::TurnEnd { .. }
    ) && let Some(agent) = &event.agent
    {
        view.stream.live.retain(|(name, _)| name != agent);
    }

    if let store::Kind::Prompt { from, text, .. } = &event.kind
        && from == "owner"
    {
        view.prompt
            .pending
            .retain(|(sent, _, _)| !text.starts_with(sent.as_str()) && !sent.starts_with(text.as_str()));
        view.stream.dirty = true;
    }

    if let (store::Kind::TurnEnd { .. }, Some((_, old, _))) = (&event.kind, &view.prompt.queued)
        && event.agent.as_deref() == Some(old.as_str())
        && let Some((new, old, text)) = view.prompt.queued.take()
    {
        view.run_replace(new, old, &text);
    }

    hint_handoff(view, event);
    hint_review(view, event);
    offer_fallback(view, event);

    if matches!(event.kind, store::Kind::Join | store::Kind::Leave) {
        view.agents.members = store::load(&view.id).map_or_default(|thread| thread.agents);
        view.prompt.mention.replaceable = view.agents.members.clone();
        view.sync_order();
        view.sync_flowbars();
    }
}

/// A phase ended (an agent's flow finished): the view suggests `> handoff`, once. A handoff
/// pays at phase changes, not at a context share: with the prompt cache a long context costs
/// 0.05-0.1x per turn, and compaction (`> compact`) covers a long single task.
fn hint_handoff(view: &mut View, event: &store::Event) {
    let store::Kind::Flow { op, .. } = &event.kind else {
        return;
    };

    // an old line of the log (the view opened on it): 0 hint
    let recent = event.ts + HINT_AGE_MS >= crate::engine::now_ms();
    if view.hints.handoff || op != "finished" || !recent {
        return;
    }

    view.hints.handoff = true;
    view.toast(format!(
        "{} finished its flow · next phase: `> handoff` (fresh thread, open comments + branch state)",
        event.agent.as_deref().unwrap_or("agent")
    ));
}

/// The 1st turn end after an edit tool wrote a file: `F3: review the diff`, once per install
/// (a marker in the data dir). New owners find the changes view. The code tab hears of each
/// such turn (`hint_reload`).
fn hint_review(view: &mut View, event: &store::Event) {
    if let store::Kind::Tool { name, input, .. } = &event.kind
        && name != "Bash"
        && !crate::engine::checkouts::edited(name, input).is_empty()
    {
        view.hints.edited = true;
    }

    if !view.hints.edited || !matches!(event.kind, store::Kind::TurnEnd { .. }) {
        return;
    }

    view.hints.edited = false;
    view.panes.code.edits_ended = event.ts;

    let marker = crate::engine::data_dir().join("review-hinted");
    let recent = event.ts + HINT_AGE_MS >= crate::engine::now_ms();
    if !recent || marker.exists() {
        return;
    }

    let _ = std::fs::write(&marker, "");

    view.toast(format!("{}: review the diff (the changes view)", Pane::Changes.f_key()));
}

/// An agent stopped on a usage limit, or ended a turn with its harness's plan window at 100 %:
/// the view offers an agent on another harness or account to take over (ctrl+. → r), once per pair.
fn offer_fallback(view: &mut View, event: &store::Event) {
    let Some(agent) = event.agent.as_deref() else { return };
    let stopped = matches!(event.kind, store::Kind::Resume { .. });
    let ended = matches!(event.kind, store::Kind::TurnEnd { .. });
    if !(stopped || ended) || event.ts + HINT_AGE_MS < crate::engine::now_ms() {
        return;
    }

    let Some((_, harness)) = view.agents.harness_of.iter().find(|(name, _)| name == agent).cloned() else {
        return;
    };

    let windows = crate::engine::limits::read();
    if ended && !crate::domain::limit_fallback::full(&windows, &harness) {
        return;
    }

    let Some(new) =
        crate::domain::limit_fallback::fallback(&view.agents.harness_of, &view.agents.members, &harness, &windows)
    else {
        return;
    };

    let pair = (agent.to_string(), new.clone());
    if view.limit_offer.as_ref() == Some(&pair) {
        return;
    }

    let label = crate::engine::accounts::label(&harness);

    view.limit_offer = Some(pair);
    view.toast(format!(
        "{agent}: {label} plan window at 100 % · ctrl+. → r: @{new} takes over (⇄ replace)"
    ));
}

/// A log line older than this (ms) gives 0 hint.
const HINT_AGE_MS: u64 = 60_000;

#[cfg(test)]
#[path = "thread_view_handoff_hint_tests.rs"]
mod handoff_hint_tests;

#[cfg(test)]
#[path = "thread_view_limit_offer_tests.rs"]
mod limit_offer_tests;
