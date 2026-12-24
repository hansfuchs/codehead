//! A sequence step's `check`: codehead runs it once the agent reports the step done, its exit code decides.

use super::sequence_guest::runner;
use super::sequence_waits::report_owner_wait;
use super::sequences::{sequence_ctx, sequence_enter, sequence_finished, sequence_save};
use super::{Host, Input, Value, json};
use crate::engine::sequences::run::{CHECK_MAX, Moved, SequenceState};
use crate::engine::sequences::{Finding, Resolved};

/// A finding's text keeps this many chars: 1 row per finding under the owner's call.
const FINDING_CHARS: usize = 160;

/// A finished check of AGENT's step NODE (node id).
pub(crate) struct SequenceCheck {
    agent: String,
    node: String,
    /// `node_started` of its step: a jump back to the same step gets its own check.
    pub(super) started: u64,
    result: crate::engine::checks::StepCheck,
}

impl Host {
    /// AGENT reports STEP done and STEP has a check: it runs now, the agent ends its turn.
    pub(super) fn start_sequence_check(
        &mut self,
        agent: &str,
        state: &mut SequenceState,
        step: &Resolved,
    ) -> Result<Value, String> {
        if state.checking {
            return Err("codehead runs this step's check now: end your turn, the result comes as a message".into());
        }

        let dir = self.thread()?.work_dir();
        let commands = crate::engine::checks::step_commands(&dir, &step.check)?;
        let sender = self.inputs.clone().ok_or("0 host loop for the check")?;

        state.checking = true;
        sequence_save(agent, state, self)?;

        let label = if commands.is_empty() {
            "0 command".to_string()
        } else {
            commands.join(" && ")
        };

        self.sequence_log(agent, "step", format!("⧗ check `{label}` runs · {}", step.title));

        let (agent, node, started) = (agent.to_string(), step.id.clone(), state.node_started);

        self.checks_running += 1;

        std::thread::spawn(move || {
            let timeout = crate::engine::checks::step_timeout(&dir);
            let result = crate::engine::checks::run_step(&dir, &commands, timeout);

            let _ = sender.send(Input::Check(SequenceCheck {
                agent,
                node,
                started,
                result,
            }));
        });

        Ok(json!({"checking": label}))
    }

    /// The last host ended while a step's check ran: it runs again, 0 result comes from the old one.
    pub(super) fn restart_sequence_checks(&mut self, agents: &[String]) {
        for agent in agents {
            restart_check(agent, self);
        }
    }

    /// The sequence moves, or the failures go to the agent (`later`: the host loop delivers them).
    pub(super) fn sequence_check_done(&mut self, done: SequenceCheck) {
        let SequenceCheck {
            agent,
            node,
            started,
            result,
        } = done;

        self.checks_running = self.checks_running.saturating_sub(1);

        let Ok((_, mut state, _, nodes)) = sequence_ctx(&agent, self) else {
            return;
        };

        // a skip, jump or switch meanwhile: the result is moot
        let current = nodes.get(state.node).cloned();
        let runs = state.checking && state.node_started == started;
        let Some(step) = current.filter(|current| runs && current.id == node) else {
            return;
        };

        let agent = agent.as_str();
        let command = &result.command;

        if result.passed {
            self.sequence_log(agent, "step", format!("✓ check `{command}` passed · {}", step.title));
            let moved = state.check_passed(&nodes, crate::engine::now_ms());

            moved_on(agent, &state, &step, moved, self);
        } else {
            check_failed(agent, &mut state, &nodes, &step, &result, self);
        }
    }
}

fn restart_check(agent: &str, host: &mut Host) {
    let Ok((_, mut state, _, nodes)) = sequence_ctx(agent, host) else {
        return;
    };
    if !std::mem::take(&mut state.checking) || state.finished {
        return;
    }

    let started = match nodes.get(state.node) {
        Some(step) => host.start_sequence_check(agent, &mut state, step),
        None => Err("its step is gone".into()),
    };

    if let Err(error) = started {
        state.checking = false;

        let _ = sequence_save(agent, &state, host);

        host.sequence_log(agent, "warn", format!("the step's check did not run again: {error}"));
    }
}

fn moved_on(agent: &str, state: &SequenceState, step: &Resolved, moved: Moved, host: &mut Host) {
    if sequence_save(agent, state, host).is_err() {
        return;
    }

    let _ = match moved {
        Moved::Wait(wait) => Ok(report_owner_wait(host, agent, step, state, &String::new(), &wait)),
        Moved::Finished => sequence_finished(agent, None, host),
        Moved::To(_) => sequence_enter(agent, None, None, host),
    };
}

fn check_failed(
    agent: &str,
    state: &mut SequenceState,
    nodes: &[Resolved],
    step: &Resolved,
    result: &crate::engine::checks::StepCheck,
    host: &mut Host,
) {
    let at = state.node;
    let failed = state.check_failed(nodes, crate::engine::now_ms());

    if sequence_save(agent, state, host).is_err() {
        return;
    }

    let round = match failed {
        Ok(round) => round,
        Err(wait) => {
            report_owner_wait(host, agent, step, state, &String::new(), &wait);
            return;
        }
    };

    let command = &result.command;

    let back = nodes
        .get(state.node)
        .filter(|_| state.node != at)
        .map_or_default(|back| format!(" · back to {}", back.title));

    host.sequence_log(
        agent,
        "warn",
        format!(
            "✗ check `{command}` failed ({round}/{CHECK_MAX}) · {}{back}",
            step.title
        ),
    );

    // the step that fixes: the agent step above a check step, else this step (maybe a guest's)
    let fixer = nodes.get(state.node).map_or(agent, |node| runner(agent, node));

    host.later.push((
        fixer.to_string(),
        format!(
            "[codehead check] `{command}` failed after step “{}” (round {round}/{CHECK_MAX}). Fix the cause, then call `sequence` op step again: codehead runs the check again.\nFailures (filtered):\n```text\n{}\n```",
            step.title, result.digest
        ),
    ));
}

/// The verdict of a `sequence` op step: (fail, its blocking findings at a `file:line`).
pub(super) fn read_verdict(request: &Value) -> Result<(bool, Vec<Finding>), String> {
    let fail = match request["verdict"].as_str() {
        Some("pass") => false,
        Some("fail") => true,
        _ => {
            return Err(
                "this step ends with a verdict: call `sequence` op step with `verdict` (pass / fail) and `findings` ([{file, line, blocking, text}])".into(),
            );
        }
    };

    let blocking = request["findings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|finding| finding["blocking"].as_bool() == Some(true))
        .filter_map(|finding| {
            Some(Finding {
                file: finding["file"].as_str().filter(|file| !file.is_empty())?.to_string(),
                line: finding["line"].as_u64().filter(|line| *line > 0)?,
                text: first_line(finding["text"].as_str().unwrap_or_default()),
            })
        })
        .collect();

    Ok((fail, blocking))
}

/// At most `FINDING_CHARS`: the owner's call and the next round list 1 row per finding.
fn first_line(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or_default().trim_end();

    match line.char_indices().nth(FINDING_CHARS) {
        Some((cut, _)) => format!("{}…", &line[..cut]),
        None => line.to_string(),
    }
}
