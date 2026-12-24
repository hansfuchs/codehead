//! An agent's sequence at run time: its state and its moves. Pure: the host does the I/O.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{Finding, Library, Resolved, Sequence, resolve};

/// Why the sequence waits on the owner.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Wait {
    /// A gate node: approve, or another outcome.
    Gate,
    /// An old wait of `thread.json`: a loop at its max now moves on by itself.
    LoopMax,
    /// The step's check failed `CHECK_MAX` times: 1 more round, or move on (an override).
    CheckMax,
    /// An if step's facts did not hold after its else rounds: the owner calls 1 more round, or goes on (an override).
    Call,
    /// An action step cannot go out: try again, open anyway (an override of the ship gate, logged), or skip.
    Action,
    /// The run took its sequence's budget: go on (no limit for the rest of the run), or stop.
    Budget,
}

/// Failed checks of 1 step before the sequence waits on the owner.
pub(crate) const CHECK_MAX: u32 = 3;

/// A wait of `thread.json`; an old kind (`role`: roles are gone) reads as 0 wait.
fn lenient_wait<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<Wait>, D::Error> {
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;

    Ok(value.and_then(|value| serde_json::from_value(value).ok()))
}

/// A switch to sequence SEQUENCE at node START.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Switch {
    // thread.json keeps its key: older codehead versions read it
    #[serde(rename = "flow")]
    pub sequence: String,
    #[serde(default)]
    pub start: usize,
}

/// A node that ended: how, when.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Past {
    pub node: usize,
    pub title: String,
    /// `done`, `skipped`, `approved`, `passed by agent`, `loop`, outcome label, `left`.
    pub how: String,
    pub ms: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SequenceState {
    /// Sequence slug (thread.json keeps the key `flow`: older codehead versions read it).
    #[serde(rename = "flow")]
    pub sequence: String,
    /// Its name when set (the sequence file can go).
    pub title: String,
    /// Current node.
    pub node: usize,
    /// Loop rounds per node id (the node that holds the loop).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rounds: BTreeMap<String, u32>,
    #[serde(default, deserialize_with = "lenient_wait", skip_serializing_if = "Option::is_none")]
    pub wait: Option<Wait>,
    /// `after`: the switch once this sequence ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queued: Option<Switch>,
    /// `now`: the switch at the next tool boundary of a busy agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<Switch>,
    /// The current node's text went to its agent.
    #[serde(default)]
    pub sent: bool,
    #[serde(default)]
    pub node_started: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<Past>,
    /// The last node ended.
    #[serde(default)]
    pub finished: bool,
    /// codehead runs the current node's check now.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub checking: bool,
    /// Failed checks per node id (a pass clears it).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fails: BTreeMap<String, u32>,
    /// What if steps read, per node id: `passed` / `failed` (a check), `pass` / `fail` (a verdict).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub facts: BTreeMap<String, String>,
    /// Blocking findings of the last failed verdict, per node id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub blocking: BTreeMap<String, u32>,
    /// Why the last verdict stalls its loop ("blocking findings did not go down"): the next if goes to the owner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stalled: Option<String>,
    /// Blocking findings of the last failed verdict: the next round and the owner's call list them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<Finding>,
    /// The if step that sent the current step back: its agent gets the round, not the step text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry: Option<String>,
    /// Why the owner's call: the if, its facts, the reason.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// When the run started (ms), moved on by each wait on the owner: the budget counts working time only.
    #[serde(default)]
    pub started: u64,
    /// The sequence's budget for this run (ms; 0: no limit, or the owner let it go on).
    #[serde(default)]
    pub budget_ms: u64,
    /// When the current wait on the owner began (ms).
    #[serde(default)]
    pub waiting_since: u64,
}

/// What a step-done report did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Moved {
    /// To node N.
    To(usize),
    Wait(Wait),
    Finished,
}

impl SequenceState {
    /// A new state for sequence SEQUENCE at node START.
    pub(crate) fn new(sequence: &Sequence, lib: &Library, start: usize, now: u64) -> SequenceState {
        let nodes = resolve(sequence, lib);

        SequenceState {
            sequence: sequence.slug.clone(),
            title: sequence.name.clone(),
            node: start.min(nodes.len().saturating_sub(1)),
            node_started: now,
            started: now,
            budget_ms: u64::from(sequence.budget_minutes.unwrap_or_default()) * 60_000,
            ..Default::default()
        }
    }

    /// The run waits on the owner from NOW: the budget stops counting until the answer.
    pub(crate) fn hold(&mut self, wait: Wait, now: u64) {
        self.wait = Some(wait);
        self.waiting_since = now;
    }

    /// The owner's wait is 0 working time: the budget counts on from its end.
    fn end_wait(&mut self, now: u64) {
        if self.wait.take().is_some() {
            self.started += now.saturating_sub(self.waiting_since.max(self.started));
        }
    }

    /// Working time the run used (ms): 0 of the owner's waits.
    pub(crate) fn used_ms(&self, now: u64) -> u64 {
        let until = if self.wait.is_some() {
            self.waiting_since.max(self.started)
        } else {
            now
        };

        until.saturating_sub(self.started)
    }

    pub(crate) fn round(&self, id: &str) -> u32 {
        self.rounds.get(id).copied().unwrap_or(0)
    }

    pub(super) fn leave(&mut self, nodes: &[Resolved], how: &str, now: u64) {
        if let Some(node) = nodes.get(self.node) {
            self.history.push(Past {
                node: self.node,
                title: node.title.clone(),
                how: how.into(),
                ms: now.saturating_sub(self.node_started),
            });

            // keep the file small: the last 200 nodes
            trim_history(self);
        }

        self.retry = None;
    }

    pub(super) fn enter(&mut self, to: usize, now: u64) -> Moved {
        self.end_wait(now);
        self.node = to;
        self.node_started = now;
        self.sent = false;
        self.checking = false;
        self.why = None;

        Moved::To(to)
    }

    pub(super) fn next(&mut self, nodes: &[Resolved], now: u64) -> Moved {
        if self.node + 1 >= nodes.len() {
            self.end_wait(now);
            self.finished = true;
            self.checking = false;
            return Moved::Finished;
        }

        self.enter(self.node + 1, now)
    }

    /// The current node is done. AGAIN: the loop's exit criteria are not met. PASS: an autopilot agent passes the gate.
    pub(crate) fn step_done(&mut self, nodes: &[Resolved], again: bool, pass: bool, now: u64) -> Moved {
        let Some(node) = nodes.get(self.node).cloned() else {
            self.finished = true;
            self.checking = false;
            return Moved::Finished;
        };
        if let Some(wait) = &self.wait {
            return Moved::Wait(wait.clone());
        }

        let round = self.round(&node.id) + 1;

        if let Some((to, _, _)) = node.loops.as_ref().filter(|(_, _, max)| again && round < *max) {
            self.rounds.insert(node.id.clone(), round);
            self.leave(nodes, "loop", now);
            return self.enter(*to, now);
        }

        // the loop ends: a later pass gets all its rounds again
        self.rounds.remove(&node.id);

        if node.gate && !pass {
            self.hold(Wait::Gate, now);
            return Moved::Wait(Wait::Gate);
        }

        // the owner is never a loop's exit: at its max the sequence goes on, the history says so
        let how = match (again && node.loops.is_some(), node.gate) {
            (true, _) => "loop max, moved on",
            (false, true) => "passed by agent",
            (false, false) => "done",
        };

        self.leave(nodes, how, now);

        self.next(nodes, now)
    }

    /// The owner's answer: gate `approve` or an outcome label; loop max `again` or `next`. Err: 0 such choice.
    pub(crate) fn answer(&mut self, nodes: &[Resolved], choice: &str, now: u64) -> Result<Moved, String> {
        let node = nodes.get(self.node).cloned().ok_or("0 current step")?;

        let started = self.started;
        let waited = now.saturating_sub(self.waiting_since.max(started));
        let moved = match self.wait.clone() {
            Some(Wait::Gate) => answer_gate(nodes, choice, now, &node, self),
            Some(Wait::LoopMax) => answer_loop_limit(nodes, choice, now, &node, self),
            Some(Wait::CheckMax) => answer_check_limit(nodes, choice, now, &node, self),
            Some(Wait::Call) => self.answer_call(nodes, choice, now, &node),
            Some(Wait::Action) => self.answer_action(nodes, choice, now),
            Some(Wait::Budget) => self.answer_budget(nodes, choice, now),
            None => Err("the sequence waits on 0 answer".into()),
        }?;

        // set, not added: a move on ended the wait already, a new wait or a retry did not
        self.started = started + waited;

        Ok(moved)
    }

    /// The current node's check passed: the step is done (a gate still waits).
    pub(crate) fn check_passed(&mut self, nodes: &[Resolved], now: u64) -> Moved {
        self.checking = false;

        if let Some(node) = nodes.get(self.node) {
            self.fails.remove(&node.id);
            self.facts.insert(node.id.clone(), "passed".into());
        }

        self.step_done(nodes, false, false, now)
    }

    /// The current node's check failed: Ok(the failed round, 1-based), Err(the wait) at `CHECK_MAX`.
    pub(crate) fn check_failed(&mut self, nodes: &[Resolved], now: u64) -> Result<u32, Wait> {
        self.checking = false;

        let id = nodes.get(self.node).map_or_default(|node| node.id.clone());
        let fails = self.fails.entry(id.clone()).or_default();

        *fails += 1;

        let fails = *fails;

        self.facts.insert(id, "failed".into());

        if fails >= CHECK_MAX {
            self.hold(Wait::CheckMax, now);
            return Err(Wait::CheckMax);
        }

        if let Some(back) = self.agent_above(nodes) {
            self.leave(nodes, "check failed", now);
            self.enter(back, now);
            self.sent = true;
        }

        Ok(fails)
    }

    pub(crate) fn skip(&mut self, nodes: &[Resolved], now: u64) -> Moved {
        // an if below reads the owner's skip as held
        if let Some(node) = nodes.get(self.node) {
            self.facts.insert(node.id.clone(), "skipped".into());
        }

        self.leave(nodes, "skipped", now);
        self.next(nodes, now)
    }

    pub(crate) fn jump(&mut self, nodes: &[Resolved], to: usize, now: u64) -> Result<Moved, String> {
        if to >= nodes.len() {
            return Err(format!("0 step {}", to + 1));
        }

        self.finished = false;
        self.leave(nodes, "left", now);
        Ok(self.enter(to, now))
    }
}

#[cfg(test)]
#[path = "run_tests.rs"]
mod tests;

/// The tool name of a sequence wait shown as an ask (the question picker answers it).
pub(crate) const WAIT_TOOL: &str = "FlowWait";

fn trim_history(state: &mut SequenceState) {
    if state.history.len() > 200 {
        state.history.remove(0);
    }
}

fn answer_loop_limit(
    nodes: &[Resolved],
    choice: &str,
    now: u64,
    node: &Resolved,
    state: &mut SequenceState,
) -> Result<Moved, String> {
    let (to, _, _) = node.loops.clone().ok_or("0 loop")?;

    match choice {
        "again" => {
            *state.rounds.entry(node.id.clone()).or_default() += 1;
            state.leave(nodes, "loop", now);
            Ok(state.enter(to, now))
        }
        "next" => {
            state.rounds.remove(&node.id);
            state.leave(nodes, "done", now);
            Ok(state.next(nodes, now))
        }
        other => Err(format!("loop: 0 choice {other} (again, next)")),
    }
}

fn answer_check_limit(
    nodes: &[Resolved],
    choice: &str,
    now: u64,
    node: &Resolved,
    state: &mut SequenceState,
) -> Result<Moved, String> {
    match choice {
        "again" => {
            state.fails.remove(&node.id);

            let to = state.agent_above(nodes).unwrap_or(state.node);

            Ok(state.enter(to, now))
        }
        "next" => {
            state.fails.remove(&node.id);
            state.facts.insert(node.id.clone(), "skipped".into());
            state.leave(nodes, "check overridden by owner", now);
            Ok(state.next(nodes, now))
        }
        other => Err(format!("check: 0 choice {other} (again, next)")),
    }
}

fn answer_gate(
    nodes: &[Resolved],
    choice: &str,
    now: u64,
    node: &Resolved,
    state: &mut SequenceState,
) -> Result<Moved, String> {
    if choice == "approve" {
        state.leave(nodes, "approved", now);
        return Ok(state.next(nodes, now));
    }

    let (label, to) = node
        .edges
        .iter()
        .find(|(outcome, _)| outcome == choice)
        .cloned()
        .ok_or_else(|| format!("gate: 0 outcome {choice}"))?;

    state.leave(nodes, &label, now);
    Ok(state.enter(to, now))
}
