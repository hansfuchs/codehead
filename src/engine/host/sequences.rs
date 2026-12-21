use std::ops::ControlFlow;

use super::sequence_actions::prepare_action;
use super::sequence_guest::{address, missing_guest, runner};
use super::sequence_owner::{command_sequence_answer, command_sequence_skip, command_sequence_suggest};
use super::sequence_step::advance_agent_sequence;
use super::sequence_waits::report_owner_wait;
use super::{Host, Kind, Value, json, moved_reply, store};
use crate::engine::sequences::Arrive;

impl Host {
    /// A sequence line of AGENT's sequence in the log (the event is the agent's). Steps and waits name
    /// their sequence after the mark (`▶ chore · step 1/3 implement · @ADA`).
    pub(crate) fn sequence_log(&self, agent: &str, op: &str, text: String) {
        let name = self
            .thread()
            .ok()
            .and_then(|thread| thread.sequence_of(agent))
            .map(|state| state.title)
            .filter(|title| !title.is_empty());

        let text = match (op, name, text.split_once(' ')) {
            ("step" | "wait", Some(name), Some((mark, rest))) => format!("{mark} {name} · {rest}"),
            _ => text,
        };

        self.log(Some(agent), Kind::Sequence { op: op.into(), text });
    }

    /// AGENT reached a tool boundary (or its turn ended): a pending `now` switch of its sequence stops
    /// its running turn and applies.
    pub(crate) fn sequence_boundary(&mut self, agent: &str) {
        let Ok(thread) = self.thread() else { return };
        let Some(switch) = thread.sequence_of(agent).and_then(|state| state.pending) else {
            return;
        };

        if let Some(live) = self.sessions.get_mut(agent).filter(|live| live.busy)
            && live.session.interrupt().is_ok()
        {
            live.interrupted = true;
        }

        if self.sessions.get(agent).is_some_and(|live| live.interrupted) {
            self.asks.retain(|_, (asker, _)| asker != agent);
        }

        if let Err(error) = sequence_apply(agent, &switch, None, self) {
            self.sequence_log(agent, "warn", format!("switch to {}: {error}", switch.sequence));
        }

        self.deliver_later();
    }

    /// The sequences of thread T whose current step went to 0 agent yet (a sequence set with the task):
    /// each step goes with TEXT under it (the agent's 1st message). Agents in TO: (agent, step)
    /// for the caller to send in place of TEXT; the others get theirs on their own. Marks the steps
    /// sent.
    pub(crate) fn sequence_unsent(
        &mut self,
        thread: &store::Thread,
        to: &[String],
        text: &str,
    ) -> Vec<(String, String)> {
        let mut out = Vec::new();

        prepare_unsent_steps(thread, to, text, &mut out, self);

        out
    }

    /// The `sequence_*` ops. Owner ops name the sequence's agent (`agent`; see `sequence_agent`).
    pub(crate) fn sequence_cmd(&mut self, op: &str, request: &Value) -> Result<Value, String> {
        let text = |key: &str| request[key].as_str().unwrap_or_default().to_string();
        let now = crate::engine::now_ms();

        match op {
            // the owner sets / switches an agent's sequence: MODE `now` (at the agent's next tool
            // boundary), `after` (once its current sequence ends); 0 sequence running: at once
            "flow_set" => command_sequence_set(request, text, self),
            "flow_cancel" => {
                let agent = sequence_agent(request, self)?;
                let thread = self.thread()?;
                let mut state = thread
                    .sequence_of(&agent)
                    .ok_or_else(|| format!("@{agent} has no sequence"))?;
                let what = state
                    .pending
                    .take()
                    .or(state.queued.take())
                    .ok_or("0 switch to cancel")?;

                sequence_save(&agent, &state, self)?;
                self.sequence_log(
                    &agent,
                    "set",
                    format!("switch of @{agent} to {} canceled", what.sequence),
                );
                Ok(json!({}))
            }
            // an agent reports the current step of its sequence done (`sequence` tool, op step)
            "flow_step" => advance_agent_sequence(request, text, now, self),
            // the owner answers the wait: CHOICE `approve` / an outcome (gate), `again` / `next`
            // (loop max); NOTE: the owner's words to the agent
            "flow_answer" => command_sequence_answer(request, text, now, self),
            "flow_skip" | "flow_jump" => command_sequence_skip(op, request, now, self),
            "flow_clear" => {
                let agent = sequence_agent(request, self)?;

                self.sequence_log(&agent, "clear", format!("sequence of @{agent} removed"));
                store::update(&self.id, |thread| thread.set_sequence(&agent, None))?;
                Ok(json!({}))
            }
            // an agent proposes another sequence for itself: a line for the owner
            "flow_suggest" => command_sequence_suggest(text, self),
            _ => Err(format!("unknown op {op:?}")),
        }
    }
}

fn skip_sent_step(state: &crate::engine::sequences::run::SequenceState) -> ControlFlow<()> {
    if state.sent || state.finished || state.wait.is_some() {
        return ControlFlow::Break(());
    }

    ControlFlow::Continue(())
}

/// AGENT's sequence: the thread, the sequence's state, the sequence, its nodes.
pub(super) fn sequence_ctx(
    agent: &str,
    host: &Host,
) -> Result<
    (
        store::Thread,
        crate::engine::sequences::run::SequenceState,
        crate::engine::sequences::Sequence,
        Vec<crate::engine::sequences::Resolved>,
    ),
    String,
> {
    let thread = host.thread()?;
    let mut state = thread
        .sequence_of(agent)
        .ok_or_else(|| format!("@{agent} has no sequence"))?;
    let lib = crate::engine::sequences::Library::load(Some(&thread.work_dir()));

    let sequence = match lib.sequence(&state.sequence) {
        Some(sequence) => sequence.clone(),
        None => fallback_sequence(agent, &mut state, &lib, host)?,
    };

    let nodes = crate::engine::sequences::resolve(&sequence, &lib);

    Ok((thread, state, sequence, nodes))
}

/// A sequence that is gone (a removed built-in, a deleted file): the default, with a log line. STATE
/// points to it, so the next save ends the fallback.
fn fallback_sequence(
    agent: &str,
    state: &mut crate::engine::sequences::run::SequenceState,
    lib: &crate::engine::sequences::Library,
    host: &Host,
) -> Result<crate::engine::sequences::Sequence, String> {
    let sequence = lib
        .sequence("default")
        .cloned()
        .ok_or_else(|| format!("sequence {} not found", state.sequence))?;

    host.sequence_log(
        agent,
        "warn",
        format!("sequence {} not found: the default runs", state.sequence),
    );
    state.sequence.clone_from(&sequence.slug);
    state.title.clone_from(&sequence.name);

    Ok(sequence)
}

pub(super) fn sequence_save(
    agent: &str,
    state: &crate::engine::sequences::run::SequenceState,
    host: &Host,
) -> Result<(), String> {
    let (agent, state) = (agent.to_string(), state.clone());

    store::update(&host.id, move |thread| thread.set_sequence(&agent, Some(state))).map(|_| ())
}

/// The agent whose sequence an owner op means: `agent`, else the only agent with a sequence, else
/// (0 sequence) the lead. 2+ sequences and 0 `agent`: an error that names them.
pub(super) fn sequence_agent(request: &Value, host: &Host) -> Result<String, String> {
    if let Some(agent) = request["agent"].as_str().filter(|agent| !agent.is_empty()) {
        return Ok(agent.to_string());
    }

    let thread = host.thread()?;
    let sequences = thread.sequence_map();

    match sequences.len() {
        0 => thread
            .lead()
            .map(String::from)
            .ok_or_else(|| "the thread has 0 agents".into()),
        1 => Ok(sequences.into_keys().next().unwrap_or_default()),
        _ => Err(format!(
            "2+ agents have a sequence ({}): name 1 with `agent`",
            sequences
                .keys()
                .map(|agent| format!("@{agent}"))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// The current node of AGENT's sequence starts: the agent gets its text. CALLER: the agent whose
/// `sequence` op step led here (its text goes back in the tool result, not as a message). NOTE: the
/// owner's words on top. Returns the reply for the caller.
pub(super) fn sequence_enter(
    agent: &str,
    caller: Option<&str>,
    note: Option<&str>,
    host: &mut Host,
) -> Result<Value, String> {
    let (thread, mut state, sequence, mut nodes) = sequence_ctx(agent, host)?;
    let mut decided = Vec::new();
    let arrived = state.arrive(&nodes, crate::engine::now_ms(), &mut decided);

    for line in decided {
        host.sequence_log(agent, "step", line);
    }

    sequence_save(agent, &state, host)?;

    let Some(step) = nodes.get(state.node) else {
        return sequence_finished(agent, caller, host);
    };

    match arrived {
        Arrive::Finished => return sequence_finished(agent, caller, host),
        Arrive::Wait(wait) => return Ok(report_owner_wait(host, agent, step, &state, &String::new(), &wait)),
        Arrive::Check => return host.start_sequence_check(agent, &mut state, step),
        Arrive::Agent => {}
    }

    if let Some(reply) = prepare_action(agent, &thread, &mut state, &mut nodes, host)? {
        return Ok(reply);
    }

    let step = &nodes[state.node];

    let to = runner(agent, step).to_string();

    if let Some(line) = missing_guest(agent, step) {
        host.sequence_log(agent, "warn", line);
    }

    host.sequence_log(
        agent,
        "step",
        format!("▶ step {}/{} {} · @{to}", state.node + 1, nodes.len(), step.title),
    );
    let message = crate::engine::sequences::step_message(&sequence.name, &nodes, state.node, &state, None);
    let mut message = address(agent, step, &thread, message);

    if let Some(note) = note.filter(|note| !note.trim().is_empty()) {
        message = format!("[the owner] {}\n\n{message}", note.trim());
    }

    // a thread with 0 message yet: the step goes with the task (the `prompt` op)
    let started = !thread.sessions.is_empty()
        || store::events_tail(&host.id, 1 << 20)
            .iter()
            .any(|event| matches!(&event.kind, Kind::Prompt { .. }));
    if !started {
        return Ok(moved_reply(None, None, None));
    }

    state.sent = true;
    sequence_save(agent, &state, host)?;

    if caller == Some(to.as_str()) {
        return Ok(moved_reply(Some(&message), None, None));
    }

    host.later.push((to.clone(), message));

    Ok(moved_reply(None, Some(&to), None))
}

/// AGENT's sequence ended: the queued switch starts, else the end in the log.
pub(super) fn sequence_finished(agent: &str, caller: Option<&str>, host: &mut Host) -> Result<Value, String> {
    let thread = host.thread()?;
    let state = thread.sequence_of(agent).unwrap_or_default();
    if let Some(switch) = state.queued.clone() {
        return sequence_apply(agent, &switch, caller, host);
    }

    host.sequence_log(
        agent,
        "finished",
        format!("✓ sequence {} of @{agent} finished", state.title),
    );
    Ok(json!({"text": null, "handed": null, "wait": null, "finished": true}))
}

/// AGENT's sequence switches to SWITCH: the new sequence's state, its start node enters.
fn sequence_apply(
    agent: &str,
    switch: &crate::engine::sequences::run::Switch,
    caller: Option<&str>,
    host: &mut Host,
) -> Result<Value, String> {
    let thread = host.thread()?;
    if !thread.agents.iter().any(|member| member == agent) {
        return Err(format!("@{agent} is not on the thread"));
    }

    let lib = crate::engine::sequences::Library::load(Some(&thread.work_dir()));
    let sequence = lib
        .sequence(&switch.sequence)
        .cloned()
        .ok_or_else(|| format!("sequence {} not found", switch.sequence))?;
    let state =
        crate::engine::sequences::run::SequenceState::new(&sequence, &lib, switch.start, crate::engine::now_ms());
    let old = thread.sequence_of(agent);
    let from = old
        .as_ref()
        .filter(|previous| !previous.finished || previous.queued.is_some())
        .map(|previous| previous.title.clone());

    sequence_save(agent, &state, host)?;
    let nodes = crate::engine::sequences::resolve(&sequence, &lib);
    let at = nodes.get(state.node).map_or_default(|node| node.title.clone());

    match from {
        Some(title)
            if title != sequence.name || old.as_ref().is_some_and(|previous| previous.sequence != sequence.slug) =>
        {
            host.sequence_log(
                agent,
                "switch",
                format!("sequence of @{agent}: {title} → {} (start: {at})", sequence.name),
            );
        }
        _ => host.sequence_log(
            agent,
            "set",
            format!("sequence of @{agent}: {} (start: {at})", sequence.name),
        ),
    }

    sequence_enter(agent, caller, None, host)
}

fn command_sequence_set(request: &Value, text: impl Fn(&str) -> String, host: &mut Host) -> Result<Value, String> {
    let agent = sequence_agent(request, host)?;
    let switch = crate::engine::sequences::run::Switch {
        sequence: text("flow"),
        start: request["start"].as_u64().unwrap_or(0) as usize,
    };
    let thread = host.thread()?;
    let lib = crate::engine::sequences::Library::load(Some(&thread.work_dir()));
    let sequence = lib
        .sequence(&switch.sequence)
        .ok_or_else(|| format!("sequence {} not found", switch.sequence))?;
    let switch = crate::engine::sequences::run::Switch {
        sequence: sequence.slug.clone(),
        ..switch
    };
    let name = sequence.name.clone();
    let warnings = lint_rows(sequence, &lib);
    let current = thread.sequence_of(&agent);
    let running = current.as_ref().is_some_and(|saved| !saved.finished);

    for row in warnings {
        host.sequence_log(&agent, "lint", row);
    }

    match (running, text("mode").as_str()) {
        (true, "after") => {
            let mut state = current.unwrap_or_default();

            state.queued = Some(switch);
            sequence_save(&agent, &state, host)?;
            host.sequence_log(
                &agent,
                "queued",
                format!("queued: sequence {name} after {} (@{agent})", state.title),
            );
            Ok(json!({"queued": name}))
        }
        (true, _) if host.sessions.get(&agent).is_some_and(|live| live.busy) => {
            let mut state = current.unwrap_or_default();

            state.pending = Some(switch);
            sequence_save(&agent, &state, host)?;
            host.sequence_log(
                &agent,
                "pending",
                format!("switch @{agent} to {name}: its running turn stops at its next tool boundary"),
            );
            Ok(json!({"pending": name}))
        }
        _ => sequence_apply(&agent, &switch, None, host),
    }
}

/// The lint of SEQUENCE as log rows: said once, when it is set, not on every step.
fn lint_rows(sequence: &crate::engine::sequences::Sequence, lib: &crate::engine::sequences::Library) -> Vec<String> {
    let nodes = crate::engine::sequences::resolve(sequence, lib);

    crate::engine::sequences::lint(&nodes)
        .into_iter()
        .map(|(i, text)| format!("⚠ {}: {text}", nodes[i].title))
        .collect()
}

fn save_unsent_step(
    agent: &str,
    state: &crate::engine::sequences::run::SequenceState,
    host: &mut Host,
) -> ControlFlow<()> {
    if sequence_save(agent, state, host).is_err() {
        return ControlFlow::Break(());
    }

    ControlFlow::Continue(())
}

fn prepare_unsent_steps(
    thread: &store::Thread,
    to: &[String],
    text: &str,
    out: &mut Vec<(String, String)>,
    host: &mut Host,
) {
    for (agent, saved) in thread.sequence_map() {
        if let ControlFlow::Break(()) = skip_sent_step(&saved) {
            continue;
        }

        let Ok((_, mut state, sequence, nodes)) = sequence_ctx(&agent, host) else {
            continue;
        };
        let Some(step) = nodes.get(state.node) else { continue };
        let message = crate::engine::sequences::step_message(&sequence.name, &nodes, state.node, &state, Some(text));
        let message = address(&agent, step, thread, message);
        let runs = runner(&agent, step).to_string();

        host.sequence_log(
            &agent,
            "step",
            format!("▶ step {}/{} {} · @{runs}", state.node + 1, nodes.len(), step.title),
        );
        state.sent = true;

        if let ControlFlow::Break(()) = save_unsent_step(&agent, &state, host) {
            continue;
        }

        if to.contains(&runs) {
            out.push((runs, message));
        } else {
            host.later.push((runs, message));
        }
    }
}
