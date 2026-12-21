//! An agent reports its sequence step done: refuse a wrong report, run the check, move on.

use super::sequence_actions::opened_pr;
use super::sequence_guest::runner;
use super::sequence_waits::{record_verdict, report_owner_wait};
use super::sequences::{sequence_ctx, sequence_enter, sequence_finished, sequence_save};
use super::{Host, Value, roster};
use crate::engine::sequences::run::Moved;

/// A `sequence step` call of CALLER that must not move AGENT's sequence: a switch of the owner
/// runs, another agent runs the STEP (a guest, or the owner while a guest runs), or it would pass
/// the step without its check: AGAIN where the STEP has 0 loop, a 2nd call while its check runs
/// (STATE). Err: why.
fn refuse_step(
    (agent, caller, id): (&str, &str, &str),
    again: bool,
    step: &crate::engine::sequences::Resolved,
    state: &crate::engine::sequences::run::SequenceState,
) -> Result<(), String> {
    if state.pending.is_some() {
        return Err("the owner switches the sequence: stop and wait".into());
    }

    let guest = agent != caller;
    if guest && (runner(agent, step) != caller || (!id.is_empty() && id != step.id)) {
        return Err(format!(
            "your guest step of @{agent}'s sequence is done: 0 step to report"
        ));
    }

    if runner(agent, step) != caller {
        return Err(format!("@{} runs this step: wait for its report", runner(agent, step)));
    }

    if again && step.loops.is_none() {
        return Err("again: this step has 0 loop; call sequence step without it".into());
    }

    if state.checking {
        return Err("the step's check runs: wait for its result".into());
    }

    Ok(())
}

pub(super) fn advance_agent_sequence(
    request: &Value,
    text: impl Fn(&str) -> String,
    now: u64,
    host: &mut Host,
) -> Result<Value, String> {
    let caller = text("agent");
    let of = text("of").trim().trim_start_matches('@').to_string();
    let agent = if of.is_empty() { caller.clone() } else { of };
    let (_, mut state, _, nodes) = sequence_ctx(&agent, host)
        .map_err(|_| format!("@{agent} has no sequence: 0 step to report (a guest step: pass `of`)"))?;
    if state.finished {
        return Err("the sequence finished: 0 step left".into());
    }

    let step = nodes.get(state.node).cloned().ok_or("0 current step")?;
    let pass = request["pass_gate"].as_bool().unwrap_or(false);
    if pass && roster::get(&caller).is_none_or(|profile| profile.mode != "autopilot") {
        return Err("pass_gate: only an agent on autopilot passes a gate; wait for the owner".into());
    }

    let note = text("note");
    let again = request["again"].as_bool().unwrap_or(false);

    refuse_step((&agent, &caller, &text("step")), again, &step, &state)?;

    if step.verdict && !again {
        record_verdict(request, &agent, &mut state, &nodes, host)?;
    }

    // a step with a check: codehead runs it, its exit code decides done (a loop back: 0 check)
    if !step.check.is_empty() && !again {
        return host.start_sequence_check(&agent, &mut state, &step);
    }

    let moved = state.step_done(&nodes, again, pass, now);

    sequence_save(&agent, &state, host)?;

    let url = opened_pr(&step, &caller, host).unwrap_or_default();
    let tail: String = [note.as_str(), &url]
        .into_iter()
        .filter(|part| !part.is_empty())
        .flat_map(|part| [" · ", part])
        .collect();

    match moved {
        Moved::Wait(wait) => Ok(report_owner_wait(host, &agent, &step, &state, &tail, &wait)),
        Moved::Finished => {
            host.sequence_log(
                &agent,
                "step",
                format!("✓ step {}/{} {}{tail}", nodes.len(), nodes.len(), step.title),
            );
            sequence_finished(&agent, Some(&caller), host)
        }
        Moved::To(_) => {
            if pass && step.gate {
                host.sequence_log(
                    &agent,
                    "warn",
                    format!("gate {} passed by @{agent} (autopilot){tail}", step.title),
                );
            } else if !tail.is_empty() {
                host.sequence_log(&agent, "step", format!("✓ {}{tail}", step.title));
            }

            sequence_enter(&agent, Some(&caller), None, host)
        }
    }
}
