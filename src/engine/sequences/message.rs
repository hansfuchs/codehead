//! What an agent reads at a step: the step message and the sequence outline.

use std::fmt::Write as _;

use super::arrive::round_message;
use super::run::SequenceState;
use super::{Kind, Resolved};

/// Opens the outline in a step message (a guest's message is cut there).
pub(crate) const OUTLINE_HEAD: &str = "\n\nThe sequence (▶ = this step; later steps come one at a time):\n";

/// The message an agent gets at the start of node I.
pub(crate) fn step_message(
    title: &str,
    nodes: &[Resolved],
    i: usize,
    state: &SequenceState,
    task: Option<&str>,
) -> String {
    if i == state.node
        && let Some(round) = round_message(title, nodes, state)
    {
        return round;
    }

    let node = &nodes[i];
    let mut message = format!(
        "[codehead sequence: {title} · step {}/{}: {}]\n\n",
        i + 1,
        nodes.len(),
        node.title
    );

    // step files written before the rename still name the old tool
    message.push_str(&crate::domain::shortcuts::expand(&node.text).replace("`flow` op", "`sequence` op"));

    if !node.done.is_empty() {
        let _ = write!(message, "\n\nDone when: {}", node.done);
    }

    if let Some((to, until, max)) = &node.loops {
        let round = state.round(&node.id) + 1;

        let _ = write!(
            message,
            "\n\nLoop (round {round}/{max}): when this step is done, check: {until}. Not met: `sequence` op step with `again: true` (back to step {}: {}). Met: op step without it.",
            to + 1,
            nodes[*to].title
        );
    }

    if !node.check.is_empty() {
        let _ = write!(
            message,
            "\n\nCheck: when you report this step done, codehead runs `{}`; its exit code decides done, its failures come back to you.",
            node.check
        );
    }

    if node.verdict {
        message.push_str("\n\nVerdict: end this step with `sequence` op step, `verdict` (pass / fail) and `findings` ([{file, line, blocking, text}]). Only blocking findings at a file:line count: a fail with 0 of them is a pass.");
    }

    if node.gate {
        message.push_str("\n\nGate: after this step, the owner approves before the sequence goes on. Call `sequence` op step when the step is done; then wait for the owner.");
    }

    message.push_str("\n\nWhen the step is done: call `sequence` op step (codehead MCP). Do not start the next step before it: codehead gives you the next step.");

    // the 1st step of a sequence: the whole sequence, so the agent knows what comes later
    if state.history.is_empty() && i == state.node {
        let _ = write!(message, "{OUTLINE_HEAD}{}", outline(nodes, state));
    }

    if let Some(task) = task.filter(|task| !task.trim().is_empty()) {
        let _ = write!(message, "\n\n---\n\n{task}");
    }

    message
}

/// The sequence outline: 1 line per node, the current one marked.
pub(super) fn outline(nodes: &[Resolved], state: &SequenceState) -> String {
    nodes
        .iter()
        .enumerate()
        .map(|(i, node)| {
            let mark = if i == state.node && !state.finished {
                "▶"
            } else if state.history.iter().any(|past| past.node == i) {
                "✓"
            } else {
                " "
            };

            let mut line = format!("{mark} {}. {}", i + 1, node.title);

            let _ = match node.kind {
                Kind::Check => write!(line, " [$ {}: codehead runs it]", node.check),
                Kind::If => write!(line, " [◇ if: codehead decides]"),
                Kind::Gate => write!(line, " [■ the owner decides]"),
                Kind::Action => write!(line, " [↑ {}]", node.act),
                Kind::Agent if node.gate => write!(line, " [gate]"),
                Kind::Agent => Ok(()),
            };

            if node.kind == Kind::Agent && !node.check.is_empty() {
                let _ = write!(line, " [check: {}]", node.check);
            }

            if node.verdict {
                line.push_str(" [verdict]");
            }

            if let Some((to, _, max)) = &node.loops {
                let _ = write!(line, " [loop → {}, max {max}]", to + 1);
            }

            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}
