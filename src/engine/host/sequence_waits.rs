//! What the owner reads when a sequence waits on them, and the verdicts an if step decides on.

use super::sequence_checks::read_verdict;
use super::{Host, Value, moved_reply};
use crate::engine::sequences::Resolved;
use crate::engine::sequences::run::{CHECK_MAX, SequenceState, Wait};

/// The verdict REQUEST gives the current step: an if step below reads it.
pub(super) fn record_verdict(
    request: &Value,
    agent: &str,
    state: &mut SequenceState,
    nodes: &[Resolved],
    host: &mut Host,
) -> Result<(), String> {
    let (fail, findings) = read_verdict(request)?;
    let blocking = findings.len();
    let fact = state.record_verdict(nodes, fail, findings);
    let title = nodes.get(state.node).map_or("", |node| node.title.as_str());

    host.sequence_log(agent, "step", format!("verdict {fact} · {blocking} blocking · {title}"));

    Ok(())
}

/// The owner must answer AGENT's sequence: the log says what, and why.
pub(super) fn report_owner_wait(
    host: &mut Host,
    agent: &str,
    step: &Resolved,
    state: &SequenceState,
    tail: &String,
    wait: &Wait,
) -> Value {
    let what = match wait {
        Wait::Gate => {
            let outcomes: Vec<&str> = std::iter::once("approve")
                .chain(step.edges.iter().map(|(outcome, _)| outcome.as_str()))
                .collect();

            format!(
                "⏸ gate {}: waits for the owner ({}){tail}",
                step.title,
                outcomes.join(" · ")
            )
        }
        Wait::LoopMax => format!(
            "⏸ loop of {}: max rounds reached · 1 more round, or move on{tail}",
            step.title
        ),
        Wait::Call => {
            let why = state.why.clone().unwrap_or_else(|| step.title.clone());

            format!("■ your call · {why}. 1 more round, or move on (override){tail}")
        }
        Wait::Action => format!(
            "■ your call · ↑ {}: {} · {}{tail}",
            step.title,
            state.why.clone().unwrap_or_default(),
            action_choices(state.why.as_deref())
        ),
        Wait::Budget => format!(
            "■ your call · {} · go on, or stop{tail}",
            state.why.clone().unwrap_or_default()
        ),
        Wait::CheckMax => format!(
            "⏸ check `{}` of {}: failed {} times · 1 more round, or move on (override){tail}",
            step.check, step.title, CHECK_MAX
        ),
    };

    host.sequence_log(agent, "wait", what);

    // the owner sees what the last round left open
    if matches!(wait, Wait::Call) {
        for finding in &state.findings {
            host.sequence_log(agent, "wait", format!("  · {}", finding.line()));
        }
    }

    moved_reply(None, None, Some("owner"))
}

/// The owner's choices at an action that could not go out: only the ship gate can be overridden.
fn action_choices(why: Option<&str>) -> &'static str {
    if why.is_some_and(|why| why.starts_with("ship gate")) {
        "try again, open anyway (override, logged), or skip"
    } else {
        "try again, or skip"
    }
}
