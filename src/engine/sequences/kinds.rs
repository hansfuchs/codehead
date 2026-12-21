//! Step kinds besides an agent's step: `check` (codehead runs a confirmed check), `if` (a branch
//! on facts of earlier steps), `gate` (the owner decides), `action` (the sequence's agent does a
//! fixed job: `do = "draft-pr"`). Their fields in a sequence file, and how they resolve.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{Node, Resolved};

/// The kind fields of a sequence file's `[[step]]`. 0 `kind`: the fields say it (`run` → check,
/// `when` → if, `ask` → gate, `do` → action, else agent).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Kinds {
    /// `agent`, `check`, `if`, `gate`, `action`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// check: the confirmed check it runs (`checks`, `tests`, `lint`, `types`, `format`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// if: step id → the fact it needs: `passed` / `failed` (a check), `pass` / `fail` (a verdict).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<BTreeMap<String, String>>,
    /// if: the step when every fact holds (0: the next step).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub yes: Option<String>,
    /// if: the step when a fact does not hold, at most `max` times; then the owner's call.
    #[serde(rename = "else", skip_serializing_if = "Option::is_none")]
    pub otherwise: Option<Else>,
    /// gate: the owner's question.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ask: Option<String>,
    /// gate: facts like `when`'s; all hold → the gate passes without the owner (a skipped step
    /// does not count).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skip_when: Option<BTreeMap<String, String>>,
    /// agent: `verdict`: the step ends with pass / fail and its findings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// action: the job (`pr`, `draft-pr`).
    #[serde(rename = "do", skip_serializing_if = "Option::is_none")]
    pub act: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Else {
    pub to: String,
    #[serde(default = "super::three")]
    pub max: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Kind {
    #[default]
    Agent,
    Check,
    If,
    Gate,
    Action,
}

/// An if step, resolved: the facts that must hold (step index, fact), the yes step (0: the next),
/// the else step and its max rounds (0 else: the owner's call at once).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Branch {
    pub when: Vec<(usize, String)>,
    pub yes: Option<usize>,
    pub otherwise: Option<(usize, u32)>,
}

/// Jobs an action step does.
const ACTS: [&str; 2] = ["pr", "draft-pr"];

/// Names a check step may run: confirmed checks only, never a command of a sequence file.
const RUNS: [&str; 6] = ["checks", "tests", "test", "lint", "types", "format"];

impl Kinds {
    /// The kind the fields say (an unknown `kind`: agent, `node_kind` names the error).
    pub(crate) fn kind_of(&self) -> Kind {
        if let Some(kind) = self.kind.as_deref() {
            return match kind {
                "check" => Kind::Check,
                "if" => Kind::If,
                "gate" => Kind::Gate,
                "action" => Kind::Action,
                _ => Kind::Agent,
            };
        }

        if self.run.is_some() {
            Kind::Check
        } else if self.when.is_some() {
            Kind::If
        } else if self.ask.is_some() || self.skip_when.is_some() {
            Kind::Gate
        } else if self.act.is_some() {
            Kind::Action
        } else {
            Kind::Agent
        }
    }
}

impl Kind {
    /// The kind with its article: "an if", "a check".
    pub(crate) fn named(self) -> &'static str {
        match self {
            Kind::Agent => "an agent",
            Kind::Check => "a check",
            Kind::If => "an if",
            Kind::Gate => "a gate",
            Kind::Action => "an action",
        }
    }
}

/// The nearest step above AT that does the work: an agent step of the sequence's own agent (a
/// verdict step only judges, a guest only helps). A red check and an if's else go back there.
pub(crate) fn worker_above(nodes: &[Resolved], at: usize) -> Option<usize> {
    nodes[..at.min(nodes.len())]
        .iter()
        .rposition(|node| node.kind == Kind::Agent && !node.verdict && node.agent.is_empty())
}

pub(super) fn node_kind(node: &Node, errors: &mut Vec<String>) -> Kind {
    let kind = node.kinds.kind_of();

    if let Some(other) = node.kinds.kind.as_deref().filter(|kind| !KINDS.contains(kind)) {
        errors.push(format!("kind {other}: agent, check, if, gate or action"));
    }

    stray_fields(node, kind, errors);
    kind
}

const KINDS: [&str; 5] = ["agent", "check", "if", "gate", "action"];

/// Errors of fields another kind owns: a typo never turns into a silent agent step.
fn stray_fields(node: &Node, kind: Kind, errors: &mut Vec<String>) {
    let kinds = &node.kinds;
    let owned = [
        ("run", kinds.run.is_some(), Kind::Check),
        ("when", kinds.when.is_some(), Kind::If),
        ("yes", kinds.yes.is_some(), Kind::If),
        ("else", kinds.otherwise.is_some(), Kind::If),
        ("ask", kinds.ask.is_some(), Kind::Gate),
        ("skip_when", kinds.skip_when.is_some(), Kind::Gate),
        ("output", kinds.output.is_some(), Kind::Agent),
        ("do", kinds.act.is_some(), Kind::Action),
        ("agent", node.agent.is_some(), Kind::Agent),
        ("use", node.uses.is_some(), Kind::Agent),
        ("text", node.text.is_some(), Kind::Agent),
        ("loop", node.loops.is_some(), Kind::Agent),
    ];

    for (field, set, owner) in owned {
        if set && kind != owner {
            errors.push(format!("{field}: only on {} step", owner.named()));
        }
    }

    // the check's failures go back to the step's agent: a guest has gone by then
    if node.agent.is_some() && node.check.is_some() {
        errors.push("check: not on a guest step; add a check step below".into());
    }

    // an action runs nothing to check and waits on its own: a check or gate there never fires
    for (field, set) in [("check", node.check.is_some()), ("gate", node.gate.is_some())] {
        if set && kind == Kind::Action {
            errors.push(format!(
                "{field}: not on an action step; add a check or gate step above"
            ));
        }
    }
}

/// The job an action step does (empty: 0, with an error).
pub(super) fn action_act(node: &Node, errors: &mut Vec<String>) -> String {
    let act = node.kinds.act.as_deref().unwrap_or_default().trim();

    if !ACTS.contains(&act) {
        errors.push(format!("do {act:?}: an action does {}", ACTS.join(", ")));
        return String::new();
    }

    act.to_string()
}

/// The check a check step runs (empty: 0, with an error).
pub(super) fn check_run(node: &Node, errors: &mut Vec<String>) -> String {
    let run = node
        .kinds
        .run
        .as_deref()
        .or(node.check.as_deref())
        .unwrap_or_default()
        .trim();

    if !RUNS.contains(&run) {
        errors.push(format!("run {run:?}: a check step runs {}", RUNS.join(", ")));
        return String::new();
    }

    run.to_string()
}

/// An if step's facts and targets, a gate's `skip_when` facts (ids that name 0 step: errors).
pub(super) fn branch(node: &Node, at: &impl Fn(&str) -> Option<usize>, errors: &mut Vec<String>) -> Branch {
    let kinds = &node.kinds;

    let (word, facts) = match node.kinds.kind_of() {
        Kind::Gate => ("skip_when", &kinds.skip_when),
        _ => ("when", &kinds.when),
    };

    let mut target = |what: &str, id: &str| {
        let found = at(id);

        if found.is_none() {
            errors.push(format!("{what} {id}: step not found"));
        }

        found
    };

    let when: Vec<(usize, String)> = facts
        .iter()
        .flatten()
        .filter_map(|(id, fact)| target(word, id).map(|j| (j, fact.clone())))
        .collect();
    let yes = kinds.yes.as_deref().and_then(|id| target("yes", id));
    let otherwise = kinds
        .otherwise
        .as_ref()
        .and_then(|otherwise| target("else", &otherwise.to).map(|j| (j, otherwise.max)));

    if facts.as_ref().is_none_or(BTreeMap::is_empty) {
        errors.push(format!(
            "{}: `{word}` names 0 step",
            if word == "when" { "if" } else { "gate" }
        ));
    }

    Branch { when, yes, otherwise }
}

/// Errors of the if steps' facts, once every step is resolved: a fact names a step above, of a
/// kind that has it.
pub(super) fn check_facts(nodes: &mut [Resolved]) {
    let steps: Vec<(Kind, bool, String)> = nodes
        .iter()
        .map(|node| (node.kind, node.verdict, node.id.clone()))
        .collect();

    for (i, node) in nodes.iter_mut().enumerate() {
        let Some(branch) = &node.branch else { continue };
        let word = if node.kind == Kind::Gate { "skip_when" } else { "when" };
        let bad: Vec<String> = branch
            .when
            .iter()
            .filter_map(|(j, fact)| fact_error(word, i, &steps[*j], *j, fact))
            .collect();

        node.errors.extend(bad);
    }
}

/// The error of fact FACT of step J, read at step I (0: it fits).
fn fact_error(
    word: &str,
    i: usize,
    (kind, verdict, id): &(Kind, bool, String),
    j: usize,
    fact: &str,
) -> Option<String> {
    if j >= i {
        return Some(format!("{word} {id}: a step above only"));
    }

    match kind {
        Kind::Check if matches!(fact, "passed" | "failed") => None,
        Kind::Check => Some(format!("{word} {id} = {fact}: {id} is a check: passed / failed")),
        Kind::Agent if *verdict && matches!(fact, "pass" | "fail") => None,
        Kind::Agent if *verdict => Some(format!("{word} {id} = {fact}: {id} gives a verdict: pass / fail")),
        _ => Some(format!("{word} {id}: {id} has 0 fact (a check or a verdict step)")),
    }
}

/// `output`: `verdict` or 0.
pub(super) fn verdict_output(node: &Node, errors: &mut Vec<String>) -> bool {
    match node.kinds.output.as_deref() {
        None => false,
        Some("verdict") => true,
        Some(other) => {
            errors.push(format!("output {other}: only `verdict`"));
            false
        }
    }
}

#[cfg(test)]
#[path = "kinds_tests.rs"]
mod tests;
