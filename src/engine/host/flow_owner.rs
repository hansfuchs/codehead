//! The owner's answers to a flow (answer a wait, skip or jump a step) and an agent's proposal
//! of another flow.

use super::flows::{flow_agent, flow_ctx, flow_enter, flow_finished, flow_save};
use super::{Host, Value, json};

pub(super) fn command_flow_suggest(text: impl Fn(&str) -> String, host: &mut Host) -> Result<Value, String> {
    let thread = host.thread()?;
    let lib = crate::engine::flows::Library::load(Some(&thread.work_dir()));

    let flow = lib.flow(&text("flow")).ok_or_else(|| {
        format!(
            "flow {} not found. flows: {}",
            text("flow"),
            lib.flows
                .iter()
                .map(|listed| listed.slug.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    })?;

    host.flow_log(
        &text("agent"),
        "suggest",
        format!(
            "@{} suggests flow {} · {} · agents box (shift+tab) → flow to switch",
            text("agent"),
            flow.name,
            text("reason")
        ),
    );
    Ok(json!({}))
}

pub(super) fn command_flow_skip(op: &str, request: &Value, now: u64, host: &mut Host) -> Result<Value, String> {
    let agent = flow_agent(request, host)?;
    let (_, mut state, _, nodes) = flow_ctx(&agent, host)?;
    let from = nodes.get(state.node).map_or_default(|node| node.title.clone());

    if op == "flow_skip" {
        state.skip(&nodes, now);
        flow_save(&agent, &state, host)?;
        host.flow_log(&agent, "skip", format!("owner skipped {from}"));
    } else {
        let to = request["node"].as_u64().ok_or("flow_jump: `node` required")? as usize;

        state.jump(&nodes, to, now)?;
        flow_save(&agent, &state, host)?;
        host.flow_log(&agent, "jump", format!("owner: {from} → {}", nodes[to].title));
    }

    if state.finished {
        return flow_finished(&agent, None, host);
    }

    flow_enter(&agent, None, None, host)
}

fn finish_answered_flow(
    agent: &str,
    state: &crate::engine::flows::run::FlowState,
    host: &mut Host,
) -> Option<Result<Value, String>> {
    if state.finished {
        return Some(flow_finished(agent, None, host));
    }

    None
}

pub(super) fn command_flow_answer(
    request: &Value,
    text: impl Fn(&str) -> String,
    now: u64,
    host: &mut Host,
) -> Result<Value, String> {
    let agent = flow_agent(request, host)?;
    let (_, mut state, _, nodes) = flow_ctx(&agent, host)?;
    let choice = text("choice");
    let title = nodes.get(state.node).map_or_default(|node| node.title.clone());

    state.answer(&nodes, &choice, now)?;
    flow_save(&agent, &state, host)?;
    host.flow_log(&agent, "answer", format!("owner: {choice} · {title}"));

    if let Some(reply) = finish_answered_flow(&agent, &state, host) {
        return reply;
    }

    flow_enter(&agent, None, Some(&text("note")), host)
}

/// The owner's message TEXT for AGENT. Its flow waits for the owner: a line on top says the wait
/// stays (a message is 0 approval: the agent must not go on to the next step).
pub(super) fn with_wait_note(thread: &crate::engine::store::Thread, agent: &str, text: &str) -> String {
    let waits = thread
        .flow_of(agent)
        .is_some_and(|state| state.wait.is_some() && !state.finished);

    if waits {
        format!("{WAIT_NOTE}\n\n{text}")
    } else {
        text.to_string()
    }
}

/// On top of an owner's message to an agent whose flow waits.
pub(crate) const WAIT_NOTE: &str = "[codehead: your flow still waits for the owner's decision. This message is not the decision: answer it, or apply it to the work the wait is about. 0 work on later steps; codehead sends the next step after the decision.]";
