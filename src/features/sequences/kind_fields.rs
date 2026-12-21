//! The node editor's fields of a check, if, gate or action step, and of an agent step's guest.

use std::collections::BTreeMap;

use super::{Node, TextArea, input, sequences::Kind};
use crate::engine::sequences::{Else, Kinds};

type Field = (&'static str, TextArea, bool);

/// The fields of NODE's kind after its label (an agent: its guest and output).
pub(super) fn kind_fields(node: &Node) -> Vec<Field> {
    let kinds = &node.kinds;
    let field =
        |label, placeholder, text: Option<&str>| (label, input(true, placeholder, text.unwrap_or_default()), false);

    match kinds.kind_of() {
        Kind::Agent => vec![
            field(
                "agent",
                "@agent: a guest runs this step (empty: the sequence's agent)",
                node.agent.as_deref(),
            ),
            field(
                "output",
                "verdict: the step ends with pass / fail (empty: work)",
                kinds.output.as_deref(),
            ),
        ],
        Kind::Check => vec![field(
            "run",
            "checks, tests, lint, types or format",
            kinds.run.as_deref(),
        )],
        Kind::If => vec![
            field(
                "when",
                "checks passed, review pass: all must hold",
                Some(&facts_text(kinds.when.as_ref())),
            ),
            field(
                "yes",
                "the step id when all hold (empty: the next step)",
                kinds.yes.as_deref(),
            ),
            field(
                "else",
                "implement max 3: back there, then your call",
                Some(&else_text(kinds)),
            ),
        ],
        Kind::Gate => vec![
            field("ask", "your question at this step", kinds.ask.as_deref()),
            field(
                "skip when",
                "checks passed: then it does not ask",
                Some(&facts_text(kinds.skip_when.as_ref())),
            ),
        ],
        Kind::Action => vec![field("do", "pr or draft-pr", kinds.act.as_deref())],
    }
}

/// The kind fields' texts into NODE.
pub(super) fn store_kind_fields(field_text: impl Fn(&str) -> String, node: &mut Node) {
    let text = |label: &str| Some(field_text(label).trim().to_string()).filter(|text| !text.is_empty());
    let kinds = &mut node.kinds;

    match kinds.kind_of() {
        Kind::Agent => {
            node.agent = text("agent").map(|agent| agent.trim_start_matches('@').to_string());
            kinds.output = text("output");
        }
        Kind::Check => kinds.run = text("run"),
        Kind::If => {
            kinds.when = Some(parse_facts(&field_text("when")));
            kinds.yes = text("yes");
            kinds.otherwise = text("else").map(|text| parse_else(&text));
        }
        Kind::Gate => {
            kinds.ask = text("ask");
            kinds.skip_when = text("skip when").map(|text| parse_facts(&text));
        }
        Kind::Action => kinds.act = text("do"),
    }
}

fn facts_text(facts: Option<&BTreeMap<String, String>>) -> String {
    let pairs = facts.into_iter().flatten().map(|(id, fact)| format!("{id} {fact}"));

    pairs.collect::<Vec<_>>().join(", ")
}

/// `checks passed, review pass` → {checks: passed, review: pass}; a word alone: `passed`.
fn parse_facts(text: &str) -> BTreeMap<String, String> {
    text.split(',')
        .filter_map(|pair| {
            let mut words = pair.split_whitespace();
            let id = words.next()?;

            Some((id.to_string(), words.next().unwrap_or("passed").to_string()))
        })
        .collect()
}

fn else_text(kinds: &Kinds) -> String {
    kinds
        .otherwise
        .as_ref()
        .map_or_default(|otherwise| format!("{} max {}", otherwise.to, otherwise.max))
}

/// `implement max 3` → back to implement at most 3 times (0 max: 3).
fn parse_else(text: &str) -> Else {
    let mut words = text.split_whitespace();
    let to = words.next().unwrap_or_default().to_string();
    let max = words
        .skip_while(|word| *word != "max")
        .nth(1)
        .and_then(|max| max.parse().ok());

    Else {
        to,
        max: max.unwrap_or(3),
    }
}

#[cfg(test)]
#[path = "sequences_kind_fields_tests.rs"]
mod tests;
