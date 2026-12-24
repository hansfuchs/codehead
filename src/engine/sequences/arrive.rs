//! What a step that is not an agent's does as it starts (if, gate, check), and the verdicts if steps read.

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use super::run::{Moved, SequenceState, Wait};
use super::{Branch, Kind, Resolved};

/// A blocking finding of a verdict: where, and what.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Finding {
    pub file: String,
    pub line: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
}

impl Finding {
    pub(crate) fn line(&self) -> String {
        format!("{}:{} {}", self.file, self.line, self.text)
            .trim_end()
            .to_string()
    }
}

/// Blocking findings a state keeps: the next round and the owner's call list them.
const FINDINGS_MAX: usize = 20;

/// What the host does with the current step after a move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Arrive {
    /// An agent's step: its text goes to the agent.
    Agent,
    /// codehead runs the step's check.
    Check,
    Wait(Wait),
    Finished,
}

/// If steps decided in a row before the owner gets the call: 0 cycle of ifs spins.
const IF_CHAIN: usize = 64;

impl SequenceState {
    /// The current step starts: past the budget it waits on the owner, unsent. If steps decide, a log line each in LOG.
    pub(crate) fn arrive(&mut self, nodes: &[Resolved], now: u64, log: &mut Vec<String>) -> Arrive {
        if self.over_budget(nodes, now) {
            return Arrive::Wait(Wait::Budget);
        }

        let mut left = IF_CHAIN;

        while left > 0 && (self.decide_if(nodes, now, log) || self.skip_gate(nodes, now, log)) {
            left -= 1;
        }

        if self.at_if(nodes) {
            self.hold(Wait::Call, now);
        }

        self.settle(nodes, now)
    }

    /// Every way into a step arrives here: past the budget, the step waits on the owner's call.
    fn over_budget(&mut self, nodes: &[Resolved], now: u64) -> bool {
        let used = self.used_ms(now);
        if self.wait.is_some() || self.finished || self.budget_ms == 0 || used < self.budget_ms {
            return false;
        }

        self.hold(Wait::Budget, now);
        self.why = Some(format!(
            "the run took {} of its {} min · {} of {} steps done",
            used / 60_000,
            self.budget_ms / 60_000,
            self.node,
            nodes.len()
        ));
        true
    }

    /// An if step to decide: a wait set by the last one (the owner's call) ends the chain.
    fn at_if(&self, nodes: &[Resolved]) -> bool {
        self.wait.is_none() && nodes.get(self.node).is_some_and(|node| node.kind == Kind::If)
    }

    /// Decides the if step it is at, if any.
    fn decide_if(&mut self, nodes: &[Resolved], now: u64, log: &mut Vec<String>) -> bool {
        if !self.at_if(nodes) {
            return false;
        }

        let node = nodes[self.node].clone();

        decide(nodes, &node, now, log, self);
        true
    }

    /// A gate whose `skip_when` facts all hold passes without the owner. Returns whether it passed.
    fn skip_gate(&mut self, nodes: &[Resolved], now: u64, log: &mut Vec<String>) -> bool {
        let Some(node) = nodes.get(self.node).filter(|node| node.kind == Kind::Gate) else {
            return false;
        };
        let Some(branch) = node.branch.as_ref().filter(|_| self.wait.is_none()) else {
            return false;
        };

        let held = branch.whole
            && branch
                .when
                .iter()
                .all(|(j, want)| self.facts.get(&nodes[*j].id) == Some(want));
        if !held {
            return false;
        }

        // the history says why, so the rail shows codehead skipped it, not the owner
        let how = format!("skipped · {}", facts_line(nodes, branch, self));

        log.push(format!("■ {}: {how}", node.title));
        self.leave(nodes, &how, now);
        yes(nodes, branch, now, self);

        true
    }

    fn settle(&mut self, nodes: &[Resolved], now: u64) -> Arrive {
        if let Some(wait) = &self.wait {
            return Arrive::Wait(wait.clone());
        }

        match nodes.get(self.node).map(|node| node.kind) {
            _ if self.finished => Arrive::Finished,
            None => Arrive::Finished,
            Some(Kind::Check) => Arrive::Check,
            Some(Kind::Gate) => {
                self.hold(Wait::Gate, now);
                Arrive::Wait(Wait::Gate)
            }
            Some(_) => Arrive::Agent,
        }
    }

    /// Returns the fact: a fail with 0 blocking FINDINGS is a pass. Findings that did not go down stall the loop.
    pub(crate) fn record_verdict(&mut self, nodes: &[Resolved], fail: bool, findings: Vec<Finding>) -> &'static str {
        let id = nodes.get(self.node).map_or_default(|node| node.id.clone());
        let blocking = findings.len() as u32;

        self.findings = findings;
        self.findings.truncate(FINDINGS_MAX);

        if !fail || blocking == 0 {
            self.blocking.remove(&id);
            self.findings.clear();
            self.facts.insert(id, "pass".into());
            return "pass";
        }

        let before = self.blocking.insert(id.clone(), blocking);

        if let Some(before) = before.filter(|before| blocking >= *before) {
            self.stalled = Some(format!("blocking findings did not go down ({before} → {blocking})"));
        }

        self.facts.insert(id, "fail".into());

        "fail"
    }

    /// A check step's agent: the nearest step above of the sequence's own agent, which fixes. None: 0 such step.
    pub(super) fn agent_above(&self, nodes: &[Resolved]) -> Option<usize> {
        if nodes.get(self.node).is_none_or(|node| node.kind != Kind::Check) {
            return None;
        }

        super::kinds::worker_above(nodes, self.node)
    }

    /// The owner's call at an if step: `again` (1 more else round) or `next` (the yes step, an override).
    pub(super) fn answer_call(
        &mut self,
        nodes: &[Resolved],
        choice: &str,
        now: u64,
        node: &Resolved,
    ) -> Result<Moved, String> {
        let branch = node.branch.clone().unwrap_or_default();

        self.stalled = None;

        match (choice, branch.otherwise) {
            ("again", Some((to, _))) => {
                let round = self.round(&node.id) + 1;

                self.rounds.insert(node.id.clone(), round);
                self.leave(nodes, "else · 1 more round, the owner's call", now);
                self.enter(to, now);
                self.retry = Some(node.id.clone());
                Ok(Moved::To(to))
            }
            ("again", None) => Err("this if has 0 else: next".into()),
            ("next", _) => {
                self.rounds.remove(&node.id);
                self.leave(nodes, "yes · overridden by the owner", now);
                Ok(yes(nodes, &branch, now, self))
            }
            (other, _) => Err(format!("your call: 0 choice {other} (again, next)")),
        }
    }

    /// The owner's answer at an action that could not go out: `again` / `open` checks it again, `next` skips it.
    pub(super) fn answer_action(&mut self, nodes: &[Resolved], choice: &str, now: u64) -> Result<Moved, String> {
        match choice {
            "again" | "open" => {
                self.wait = None;
                self.why = None;
                Ok(Moved::To(self.node))
            }
            "next" => Ok(self.skip(nodes, now)),
            other => Err(format!("action: 0 choice {other} (again, open, next)")),
        }
    }

    /// The owner's answer past the budget: `next` sends the waiting step (no limit from now on), `stop` ends all.
    pub(super) fn answer_budget(&mut self, nodes: &[Resolved], choice: &str, now: u64) -> Result<Moved, String> {
        self.wait = None;
        self.why = None;

        match choice {
            "next" => {
                self.budget_ms = 0;
                Ok(Moved::To(self.node))
            }
            "stop" => {
                self.leave(nodes, "stopped", now);
                self.finished = true;
                self.checking = false;
                Ok(Moved::Finished)
            }
            other => {
                self.wait = Some(Wait::Budget);
                Err(format!("budget: 0 choice {other} (next, stop)"))
            }
        }
    }
}

/// If step NODE decides: every fact holds → yes, else → the else step, until its max or a stalled round: the owner.
fn decide(nodes: &[Resolved], node: &Resolved, now: u64, log: &mut Vec<String>, state: &mut SequenceState) {
    let branch = node.branch.clone().unwrap_or_default();
    let fact = |j: &usize| state.facts.get(&nodes[*j].id).map(String::as_str);
    let held = branch.whole
        && branch
            .when
            .iter()
            .all(|(j, want)| fact(j).is_some_and(|got| got == want || got == "skipped"));

    if held {
        let skipped = skipped_line(nodes, &branch, state);

        log.push(format!("◇ {}: yes{skipped}", node.title));
        state.rounds.remove(&node.id);
        state.leave(nodes, "yes", now);
        yes(nodes, &branch, now, state);
        return;
    }

    let round = state.round(&node.id);
    let stalled = state.stalled.take();
    let facts = facts_line(nodes, &branch, state);

    match branch.otherwise {
        Some((to, max)) if branch.whole && round < max && stalled.is_none() => {
            log.push(format!(
                "◇ {}: else · {facts} · round {}/{max} → {}",
                node.title,
                round + 1,
                nodes[to].title
            ));
            state.rounds.insert(node.id.clone(), round + 1);
            state.leave(nodes, "else", now);
            state.enter(to, now);
            state.retry = Some(node.id.clone());
        }
        otherwise => {
            let why = match (stalled, otherwise) {
                _ if !branch.whole => "its `when` names a step that is not there".into(),
                (Some(stalled), _) => stalled,
                (None, Some((_, max))) if round > max => format!("after {round} rounds (max {max})"),
                (None, Some((_, max))) => format!("after {round}/{max} rounds"),
                (None, None) => "0 else".into(),
            };

            let why = if facts.is_empty() {
                format!("{}: {why}", node.title)
            } else {
                format!("{}: {facts} · {why}", node.title)
            };

            log.push(format!("◇ {why} · the owner's call"));
            state.why = Some(why);
            state.hold(Wait::Call, now);
        }
    }
}

/// The facts of BRANCH that hold only by the owner's skip.
fn skipped_line(nodes: &[Resolved], branch: &Branch, state: &SequenceState) -> String {
    let ids = branch.when.iter().map(|(j, _)| nodes[*j].id.as_str());
    let skipped: Vec<&str> = ids
        .filter(|id| state.facts.get(*id).is_some_and(|fact| fact == "skipped"))
        .collect();
    if skipped.is_empty() {
        return String::new();
    }

    format!(" · {}: skipped by the owner", skipped.join(", "))
}

/// The facts BRANCH reads, as they are: "review fail (2 blocking) · checks passed".
fn facts_line(nodes: &[Resolved], branch: &Branch, state: &SequenceState) -> String {
    let facts: Vec<String> = branch
        .when
        .iter()
        .map(|(j, _)| fact_now(&nodes[*j].id, state))
        .collect();

    facts.join(" · ")
}

fn fact_now(id: &str, state: &SequenceState) -> String {
    match (state.facts.get(id).map(String::as_str), state.blocking.get(id)) {
        (Some("fail"), Some(blocking)) => format!("{id} fail ({blocking} blocking)"),
        (Some(fact), _) => format!("{id} {fact}"),
        (None, _) => format!("{id}: 0 fact yet"),
    }
}

/// The message of a step an if sent back: the round, the facts, the findings to fix. None: it was not sent back.
pub(crate) fn round_message(title: &str, nodes: &[Resolved], state: &SequenceState) -> Option<String> {
    let at = state.retry.as_deref()?;
    let decider = nodes.iter().find(|node| node.id == at)?;
    let branch = decider.branch.as_ref()?;
    let step = nodes.get(state.node)?;
    let max = branch.otherwise.map_or(0, |(_, max)| max);

    let round = match state.round(at) {
        round if round > max => format!("round {round} (max {max}, the owner's extra round)"),
        round => format!("round {round}/{max}"),
    };

    let mut message = format!(
        "[codehead sequence: {title} · step {}/{}: {} · {round} of {}]\n\n{} does not hold yet: {}.",
        state.node + 1,
        nodes.len(),
        step.title,
        decider.title,
        decider.title,
        facts_line(nodes, branch, state)
    );

    if !state.findings.is_empty() {
        message.push_str("\n\nFix these blocking findings:");
    }

    for finding in &state.findings {
        let _ = write!(message, "\n- {}", finding.line());
    }

    message.push_str("\n\nThen call `sequence` op step (codehead MCP).");

    Some(message)
}

fn yes(nodes: &[Resolved], branch: &Branch, now: u64, state: &mut SequenceState) -> Moved {
    match branch.yes {
        Some(to) => state.enter(to, now),
        None => state.next(nodes, now),
    }
}

#[cfg(test)]
#[path = "arrive_tests.rs"]
mod tests;
