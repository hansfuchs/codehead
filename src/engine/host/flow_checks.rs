//! A flow step's `check`: the agent reports the step done, codehead runs the check in the
//! background, its exit code decides. Pass: the flow moves on. Fail: the failures go to the
//! agent; `CHECK_MAX` fails: the owner decides.

use super::flows::{flow_ctx, flow_enter, flow_finished, flow_save, report_owner_wait};
use super::{Host, Input, Value, json};
use crate::engine::flows::Resolved;
use crate::engine::flows::run::{CHECK_MAX, FlowState, Moved};

/// A finished check of AGENT's step NODE (node id).
pub(crate) struct FlowCheck {
    agent: String,
    node: String,
    result: crate::engine::checks::StepCheck,
}

impl Host {
    /// AGENT reports STEP done and STEP has a check: it runs now, the agent ends its turn.
    pub(super) fn start_flow_check(
        &mut self,
        agent: &str,
        state: &mut FlowState,
        step: &Resolved,
    ) -> Result<Value, String> {
        if state.checking {
            return Err("codehead runs this step's check now: end your turn, the result comes as a message".into());
        }

        let dir = self.thread()?.work_dir();
        let commands = crate::engine::checks::step_commands(&dir, &step.check)?;
        let sender = self.inputs.clone().ok_or("0 host loop for the check")?;

        state.checking = true;
        flow_save(agent, state, self)?;

        let label = if commands.is_empty() {
            "0 command".to_string()
        } else {
            commands.join(" && ")
        };

        self.flow_log(agent, "step", format!("⧗ check `{label}` runs · {}", step.title));

        let (agent, node) = (agent.to_string(), step.id.clone());

        std::thread::spawn(move || {
            let timeout = crate::engine::checks::step_timeout(&dir);
            let result = crate::engine::checks::run_step(&dir, &commands, timeout);

            let _ = sender.send(Input::Check(FlowCheck { agent, node, result }));
        });

        Ok(json!({"checking": label}))
    }

    /// A step's check ended: the flow moves, or the failures go to the agent (`later`: the host
    /// loop delivers them).
    pub(super) fn flow_check_done(&mut self, done: FlowCheck) {
        let FlowCheck { agent, node, result } = done;

        let Ok((_, mut state, _, nodes)) = flow_ctx(&agent, self) else {
            return;
        };

        // a skip, jump or switch meanwhile: the result is moot
        let current = nodes.get(state.node).cloned();

        let Some(step) = current.filter(|current| current.id == node && state.checking) else {
            return;
        };

        let agent = agent.as_str();
        let command = &result.command;

        if result.passed {
            self.flow_log(agent, "step", format!("✓ check `{command}` passed · {}", step.title));
            let moved = state.check_passed(&nodes, crate::engine::now_ms());

            moved_on(agent, &state, &step, moved, self);
        } else {
            check_failed(agent, &mut state, &nodes, &step, &result, self);
        }
    }
}

fn moved_on(agent: &str, state: &FlowState, step: &Resolved, moved: Moved, host: &mut Host) {
    if flow_save(agent, state, host).is_err() {
        return;
    }

    let _ = match moved {
        Moved::Wait(wait) => Ok(report_owner_wait(host, agent, step, &String::new(), &wait)),
        Moved::Finished => flow_finished(agent, None, host),
        Moved::To(_) => flow_enter(agent, None, None, host),
    };
}

fn check_failed(
    agent: &str,
    state: &mut FlowState,
    nodes: &[Resolved],
    step: &Resolved,
    result: &crate::engine::checks::StepCheck,
    host: &mut Host,
) {
    let failed = state.check_failed(nodes);

    if flow_save(agent, state, host).is_err() {
        return;
    }

    let round = match failed {
        Ok(round) => round,
        Err(wait) => {
            report_owner_wait(host, agent, step, &String::new(), &wait);
            return;
        }
    };

    let command = &result.command;

    host.flow_log(
        agent,
        "warn",
        format!("✗ check `{command}` failed ({round}/{CHECK_MAX}) · {}", step.title),
    );
    host.later.push((
        agent.to_string(),
        format!(
            "[codehead check] `{command}` failed after step “{}” (round {round}/{CHECK_MAX}). Fix the cause, then call `flow` op step again: codehead runs the check again.\nFailures (filtered):\n```text\n{}\n```",
            step.title, result.digest
        ),
    ));
}
