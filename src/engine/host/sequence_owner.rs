//! The owner's answers to a sequence (answer a wait, skip or jump a step) and an agent's proposal
//! of another sequence.

use super::sequence_actions::override_ship_gate;
use super::sequences::{sequence_agent, sequence_ctx, sequence_enter, sequence_finished, sequence_save};
use super::{Host, Value, json};
use crate::engine::sequences::run::Wait;

pub(super) fn command_sequence_suggest(text: impl Fn(&str) -> String, host: &mut Host) -> Result<Value, String> {
    let thread = host.thread()?;
    let lib = crate::engine::sequences::Library::load(Some(&thread.work_dir()));

    let sequence = lib.sequence(&text("flow")).ok_or_else(|| {
        format!(
            "sequence {} not found. sequences: {}",
            text("flow"),
            lib.sequences
                .iter()
                .map(|listed| listed.slug.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    })?;

    host.sequence_log(
        &text("agent"),
        "suggest",
        format!(
            "@{} suggests sequence {} · {} · agents box (shift+tab) → sequence to switch",
            text("agent"),
            sequence.name,
            text("reason")
        ),
    );
    Ok(json!({}))
}

pub(super) fn command_sequence_skip(op: &str, request: &Value, now: u64, host: &mut Host) -> Result<Value, String> {
    let agent = sequence_agent(request, host)?;
    let (_, mut state, _, nodes) = sequence_ctx(&agent, host)?;
    let from = nodes.get(state.node).map_or_default(|node| node.title.clone());

    if op == "flow_skip" {
        state.skip(&nodes, now);
        sequence_save(&agent, &state, host)?;
        host.sequence_log(&agent, "skip", format!("owner skipped {from}"));
    } else {
        let to = request["node"].as_u64().ok_or("flow_jump: `node` required")? as usize;

        state.jump(&nodes, to, now)?;
        sequence_save(&agent, &state, host)?;
        host.sequence_log(&agent, "jump", format!("owner: {from} → {}", nodes[to].title));
    }

    if state.finished {
        return sequence_finished(&agent, None, host);
    }

    sequence_enter(&agent, None, None, host)
}

fn finish_answered_sequence(
    agent: &str,
    state: &crate::engine::sequences::run::SequenceState,
    host: &mut Host,
) -> Option<Result<Value, String>> {
    if state.finished {
        return Some(sequence_finished(agent, None, host));
    }

    None
}

pub(super) fn command_sequence_answer(
    request: &Value,
    text: impl Fn(&str) -> String,
    now: u64,
    host: &mut Host,
) -> Result<Value, String> {
    let agent = sequence_agent(request, host)?;
    let (thread, mut state, _, nodes) = sequence_ctx(&agent, host)?;
    let choice = text("choice");
    let title = nodes.get(state.node).map_or_default(|node| node.title.clone());
    let open = choice == "open" && state.wait == Some(Wait::Action);
    if open && state.why.as_deref().is_some_and(|why| !why.starts_with("ship gate")) {
        return Err("open: only the ship gate can be overridden; try again, or skip".into());
    }

    if open && let Some(step) = nodes.get(state.node) {
        override_ship_gate(&thread, step)?;
    }

    state.answer(&nodes, &choice, now)?;
    sequence_save(&agent, &state, host)?;
    host.sequence_log(&agent, "answer", format!("owner: {choice} · {title}"));

    if let Some(reply) = finish_answered_sequence(&agent, &state, host) {
        return reply;
    }

    sequence_enter(&agent, None, Some(&text("note")), host)
}

/// The owner's message TEXT for AGENT. Its sequence waits for the owner: a line on top says the wait
/// stays (a message is 0 approval: the agent must not go on to the next step).
pub(super) fn with_wait_note(thread: &crate::engine::store::Thread, agent: &str, text: &str) -> String {
    let waits = thread
        .sequence_of(agent)
        .is_some_and(|state| state.wait.is_some() && !state.finished);

    if waits {
        format!("{WAIT_NOTE}\n\n{text}")
    } else {
        text.to_string()
    }
}

/// On top of an owner's message to an agent whose sequence waits.
pub(crate) const WAIT_NOTE: &str = "[codehead: your sequence still waits for the owner's decision. This message is not the decision: answer it, or apply it to the work the wait is about. 0 work on later steps; codehead sends the next step after the decision.]";
