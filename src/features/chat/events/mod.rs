use super::run::Call;
use super::{Ask, Event, Item, KID, Kind, Message, Note, Sub, Thread, usage_limit};
use crate::domain::outcome::ended::Ended;
use std::fmt::Write as FormatWrite;
use std::ops::ControlFlow;

impl Thread {
    pub(crate) fn push(&mut self, event: &Event) {
        let before = self.side_state();

        record_event(self, event);

        // busy agents, statuses, subagents: earlier turns draw them too (a run's spinner)
        if self.side_state() != before {
            self.touched.set(0);
        }

        self.logged = self.items.len();
    }

    /// ITEM into the thread as logged (a view's own note, a shell run).
    pub(crate) fn add(&mut self, item: Item) {
        self.items.push(item);
        self.logged = self.items.len();
    }

    /// Item I to change in place: the rows kept from I on are stale (`prefix`).
    pub(super) fn item_mut(&mut self, i: usize) -> Option<&mut Item> {
        self.touched.set(self.touched.get().min(i));
        self.items.get_mut(i)
    }

    /// The items GONE fits go; every index into the items follows.
    pub(crate) fn remove_items(&mut self, gone: impl Fn(&Item) -> bool) {
        let out: Vec<usize> = (0..self.items.len()).filter(|i| gone(&self.items[*i])).collect();
        let Some(first) = out.first().copied() else { return };
        let before = |at: usize| out.partition_point(|removed| *removed < at);

        let moved = |list: &mut Vec<usize>| {
            let kept = list.iter().filter(|at| !out.contains(at));

            *list = kept.map(|at| at - before(*at)).collect();
        };

        self.open_run.values_mut().for_each(moved);
        moved(&mut self.fresh);
        moved(&mut self.opened);
        self.logged -= before(self.logged);
        self.touched.set(self.touched.get().min(first));

        for at in out.iter().rev() {
            self.items.remove(*at);
        }
    }

    /// A hash of what the items' rows read besides the items.
    fn side_state(&self) -> u64 {
        use std::hash::{Hash, Hasher};

        let mut hasher = std::collections::hash_map::DefaultHasher::new();

        let sorted = |set: Vec<String>| {
            let mut set = set;

            set.sort();
            set
        };

        sorted(self.busy.iter().cloned().collect()).hash(&mut hasher);
        sorted(self.scanning.iter().cloned().collect()).hash(&mut hasher);
        sorted(self.status.iter().map(|entry| format!("{entry:?}")).collect()).hash(&mut hasher);
        sorted(self.models.iter().map(|entry| format!("{entry:?}")).collect()).hash(&mut hasher);

        // only what changes in a subagent after its start: a log replay pushes each event, so 0 prompt text is hashed
        for sub in &self.subs {
            (&sub.id, &sub.state, sub.end, sub.result.len(), sub.resumed).hash(&mut hasher);
        }

        hasher.finish()
    }

    /// AGENT works: in a turn, or its subagents run.
    pub(crate) fn working(&self, agent: &str) -> bool {
        self.busy.contains(agent) || self.subs.iter().any(|sub| sub.running() && sub.master == agent)
    }
    /// A message of AGENT: the thoughts before it go in.
    pub(super) fn text(&mut self, agent: String, text: String, ts: u64) {
        push_text(self, agent, text, ts);
    }
    /// Items of the runs still open (an agent's calls append to them in place).
    pub(crate) fn open_runs(&self) -> Vec<usize> {
        self.open_run.values().flatten().copied().collect()
    }
    /// The owner's messages, oldest first (compose history).
    pub(crate) fn sent(&self) -> Vec<String> {
        self.items
            .iter()
            .filter_map(|item| match item {
                Item::Prompt { from, text, .. } => (from == "owner").then(|| text.clone()),
                Item::Shell { command, .. } => Some(format!("!{command}")),
                _ => None,
            })
            .collect()
    }
    /// The last messages of AGENT, oldest first, max. CHARS (a handoff).
    pub(crate) fn last_of(&self, agent: &str, chars: usize) -> String {
        last_of_thread(self, agent, chars)
    }
}

fn settle_ask(event: &Event, agent: String, id: &String, allow: bool, label: &str, thread: &mut Thread) {
    if let Some(i) = thread.asks.iter().position(|ask| &ask.id == id) {
        push_settled(event, agent, allow, label, thread, i);
    }
}

fn push_settled(event: &Event, agent: String, allow: bool, label: &str, thread: &mut Thread, i: usize) {
    let ask = thread.asks.remove(i);
    let qs = ask.questions();

    let question = if qs.is_empty() {
        let mut query = ask.summary();

        if let Some(cmd) = ask.input["command"].as_str() {
            write!(query, "\n$ {cmd}").unwrap();
        }

        query
    } else if let [(question, ..)] = qs.as_slice() {
        question.clone()
    } else {
        // numbered: the owner's answer lists its picks under the same numbers
        qs.iter()
            .enumerate()
            .map(|(i, (question, ..))| format!("{}. {question}", i + 1))
            .collect::<Vec<_>>()
            .join("\n\n")
    };

    thread.items.push(Item::Settled {
        agent,
        question,
        answer: label.to_owned(),
        allow,
        permission: qs.is_empty(),
        asked: ask.ts,
        ts: event.ts,
    });
}

/// AGENT's turn or its time on the thread is over: 0 call, thought or ask of it stays open.
fn close_work(event: &Event, agent: &str, how: &Ended, thread: &mut Thread) {
    // thoughts at the turn's end: into its open run, else a message of their own
    if let Some(rest) = thread.pending.remove(agent) {
        if let Some(run) = thread.last_open(agent) {
            let at = run.calls.len();

            run.thoughts.extend(rest.into_iter().map(|thought| (at, thought)));
        } else {
            thread.pending.insert(agent.to_string(), rest);
            thread.text(agent.to_string(), String::new(), event.ts);
        }
    }

    thread.cut_calls(agent, how, event.ts);
    thread.open_run.remove(agent);
    thread.busy.remove(agent);
    thread.summarized(agent);
    thread.asks.retain(|ask| ask.agent != agent);
}

fn end_turn(event: &Event, agent: String, error: Option<&str>, thread: &mut Thread) {
    let how = match error {
        Some(crate::engine::host::INTERRUPTED) => Ended::ByOwner,
        Some("session ended") => Ended::WithCodehead,
        _ => Ended::Unseen,
    };

    close_work(event, &agent, &how, thread);
    thread.open_red(&agent);
    thread.turn_ends(&agent, event.ts, error.is_none());
    thread.note_due(&agent);

    match error {
        None | Some("session ended") => {}
        Some(crate::engine::host::INTERRUPTED) => {
            thread.note(Note::line(agent, "stopped, as you asked"));
        }
        Some(err) if usage_limit(err) => thread.limit_reached(&agent, err, event.ts),
        Some(err) => thread.note_error(&agent, err),
    }
}

fn push_status(agent: String, state: &str, note: &str, thread: &mut Thread) {
    thread.status.insert(agent.clone(), (state.to_owned(), note.to_owned()));

    // `working` gets 0 chat row: the agent card shows it, and the note says what its next messages say anyway
    if state == "working" {
        return;
    }

    thread.note_status(agent, state, note);
}

fn end_subagent(event: &Event, agent: String, id: &String, state: &str, result: &String, thread: &mut Thread) {
    if let Some(i) = thread.subs.iter().position(|sub| &sub.id == id && sub.running()) {
        let sub = &mut thread.subs[i];

        // the row tells the first report of its subagent, not the one of a rerun
        let rerun = sub.resumed;

        sub.state = Some(state.to_owned());
        sub.result.clone_from(result);
        sub.end = event.ts;

        // its row is still among the last ones: it tells the report
        if !rerun && matches!(state, "done" | "failed") && thread.delegated_open(&agent, id) {
            return;
        }

        thread.runs += 1;
        thread.items.push(Item::Sub {
            agent,
            sub: i,
            ts: event.ts,
            key: thread.runs,
        });
    }
}

fn last_of_thread(thread: &Thread, agent: &str, chars: usize) -> String {
    let mut out: Vec<&str> = Vec::new();
    let mut taken = 0;

    for item in thread.items.iter().rev() {
        if let ControlFlow::Break(()) = take_text(agent, chars, &mut out, &mut taken, item) {
            break;
        }
    }

    out.reverse();
    out.join("\n\n")
}

fn take_text<'text>(
    agent: &str,
    chars: usize,
    out: &mut Vec<&'text str>,
    taken: &mut usize,
    item: &'text Item,
) -> ControlFlow<()> {
    if let Item::Text {
        agent: author, text, ..
    } = item
        && author == agent
    {
        *taken += text.len();

        if *taken > chars && !out.is_empty() {
            return ControlFlow::Break(());
        }

        out.push(text);
    }

    ControlFlow::Continue(())
}

fn rerun_subagent(event: &Event, id: &String, thread: &mut Thread) {
    let last = thread.subs.iter().rposition(|sub| &sub.id == id);

    if let Some(old) = last.map(|i| &thread.subs[i]).filter(|sub| !sub.running()) {
        let rerun = Sub {
            start: event.ts,
            state: None,
            result: String::new(),
            end: 0,
            resumed: true,
            ..old.clone()
        };

        thread.subs.push(rerun);
    }
}

fn push_prompt(event: &Event, from: &String, to: &Vec<String>, text: &str, thread: &mut Thread) {
    for recipient in to {
        thread.settle_bands(recipient);
    }

    // the line of the limit tells it
    if from == "codehead" && text == crate::engine::host::RESUME_NOTE {
        return;
    }

    if from != "owner" {
        thread.runs += 1;

        let same = |item: &&Message| item.from == *from && item.to == *to && item.has_scores();
        let before = thread.items.iter().rev().filter_map(Item::message).find(same);
        let message = Message::new(from, to, text, (event.ts, thread.runs), before);

        thread.items.push(Item::Message(Box::new(message)));
        return;
    }

    thread.items.push(Item::Prompt {
        from: from.clone(),
        to: to.clone(),
        text: text.to_owned(),
        ts: event.ts,
    });
}

fn push_text(thread: &mut Thread, agent: String, text: String, ts: u64) {
    let thoughts = thread.pending.remove(&agent).unwrap_or_default();

    let key = if thoughts.is_empty() {
        0
    } else {
        thread.thought_keys += 1;
        thread.thought_keys
    };

    thread.items.push(Item::Text {
        agent,
        text,
        ts,
        thoughts,
        key,
    });
}

fn record_event(thread: &mut Thread, event: &Event) {
    let agent = event.agent.clone().unwrap_or_default();

    match &event.kind {
        Kind::Prompt { .. } => record_prompt(thread, event, agent),
        Kind::Text { .. } => record_text(thread, event, agent),
        Kind::Thought { .. } => record_thought(thread, event, agent),
        Kind::Tool { .. } => record_tool(thread, event, &agent),
        Kind::ToolResult { .. } => record_tool_result(thread, event, &agent),
        Kind::Ask { .. } => record_ask(thread, event, agent),
        Kind::Answer { .. } => record_answer(thread, event, agent),
        Kind::TurnStart => record_turn_start(thread, event, agent),
        Kind::Scan { .. } => record_scan(thread, event, agent),
        Kind::Resume { .. } => record_resume(thread, event, &agent),
        Kind::TurnEnd { .. } => record_turn_end(thread, event, agent),
        Kind::Session { .. } => record_session(thread, event, agent),
        Kind::Status { .. } => record_status(thread, event, agent),
        Kind::Join => record_join(thread, event, agent),
        Kind::Leave => record_leave(thread, event, agent),
        Kind::Error { .. } => record_error(thread, event, &agent),
        Kind::Guard { .. } => record_guard(thread, event, agent),
        Kind::Shell { .. } => record_shell(thread, event, agent),
        // sequence lines: 0 chat rows (the agent card shows the step, a click on it the sequence box)
        Kind::Sequence { .. } => record_sequence(thread, event, agent),
        Kind::Edits { .. } => record_edits(thread, event, agent),
        Kind::Comments { summary } => thread.note_comments(agent, summary),
        // a running sub-thread has 0 chat rows (the sub-threads row shows it); its end is a message of its agent
        Kind::SubThread { .. } => record_sub_thread(thread, event, agent),
        Kind::SubStart { .. } => record_sub_start(thread, event, agent),
        Kind::SubInfo { .. } => record_sub_info(thread, event, agent),
        Kind::SubEnd { .. } => record_sub_end(thread, event, agent),
        // an ended subagent runs again as a new `Sub` (same id): the old one keeps its report and row
        Kind::SubResume { .. } => record_sub_resume(thread, event, agent),
        Kind::Compact { .. } => record_compact(thread, event, agent),
        Kind::Moved { .. } => record_moved(thread, event, agent),
        // sizes for the token report: 0 chat rows
        Kind::Prefix { .. } => {}
        Kind::Checks {
            running,
            runs,
            moved,
            pid,
        } => thread.record_checks(event.ts, (running, runs, *moved), *pid),
        Kind::Effect(effect) => thread.place_effect(event, &agent, effect),
    }
}

fn push_leave(event: &Event, agent: String, thread: &mut Thread) {
    close_work(event, &agent, &Ended::ByOwner, thread);
    thread.note_crowd(agent, "left");
}

fn push_subthread(event: &Event, agent: String, title: &str, state: &str, text: &str, thread: &mut Thread) {
    if state == "running" || state == "held" {
        return;
    }

    let agent = if agent.is_empty() { KID.to_string() } else { agent };

    thread.items.push(Item::Kid {
        agent,
        title: title.to_string(),
        state: state.to_string(),
        text: text.to_string(),
        ts: event.ts,
    });
}
fn update_subagent(thread: &mut Thread, id: &str, transcript: &str, task: &str) {
    let Some(subagent) = thread.subs.iter_mut().rev().find(|subagent| subagent.id == id) else {
        return;
    };

    if !transcript.is_empty() {
        transcript.clone_into(&mut subagent.transcript);
    }

    if !task.is_empty() {
        task.clone_into(&mut subagent.task);
    }
}

mod stretch;
pub(crate) use stretch::Change;

mod records;
use records::{
    record_answer, record_ask, record_compact, record_edits, record_error, record_guard, record_join, record_leave,
    record_moved, record_prompt, record_resume, record_scan, record_sequence, record_session, record_shell,
    record_status, record_sub_end, record_sub_info, record_sub_resume, record_sub_start, record_sub_thread,
    record_text, record_thought, record_tool, record_tool_result, record_turn_end, record_turn_start,
};
