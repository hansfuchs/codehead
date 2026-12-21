//! The arcs of a sequence's rail: loops back, gate outcomes, an if's else and yes.

use crate::engine::sequences::{Branch, Resolved};

/// An arc FROM (its label) TO another node.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Arc {
    pub from: usize,
    pub to: usize,
    pub label: String,
    pub loops: bool,
}

/// The arcs of NODES: loops (back), gate outcomes, an if's else and yes.
pub(crate) fn arcs(nodes: &[Resolved], rounds: impl Fn(&str) -> u32) -> Vec<Arc> {
    let mut arcs = Vec::new();

    for (i, node) in nodes.iter().enumerate() {
        push_node_arcs(&rounds, &mut arcs, i, node);
    }

    arcs
}

fn push_node_arcs(rounds: &impl Fn(&str) -> u32, arcs: &mut Vec<Arc>, i: usize, node: &Resolved) {
    if let Some((to, until, max)) = &node.loops {
        let done = rounds(&node.id);

        let round = if done > 0 {
            format!(" · round {}/{max}", done + 1)
        } else {
            format!(" · max {max}")
        };

        arcs.push(Arc {
            from: i,
            to: *to,
            label: format!("↺ {}{round}", if until.is_empty() { "loop" } else { until }),
            loops: true,
        });
    }

    if let Some(branch) = &node.branch {
        branch_arcs(rounds(&node.id), arcs, i, branch);
    }

    for (key, to) in &node.edges {
        arcs.push(Arc {
            from: i,
            to: *to,
            label: key.clone(),
            loops: false,
        });
    }
}

/// An if step's arcs: else (back, its rounds) and a yes that skips ahead.
fn branch_arcs(done: u32, arcs: &mut Vec<Arc>, i: usize, branch: &Branch) {
    if let Some((to, max)) = branch.otherwise {
        let round = match done {
            0 => format!("max {max}"),
            done if done > max => format!("round {done} (max {max})"),
            done => format!("round {done}/{max}"),
        };

        arcs.push(Arc {
            from: i,
            to,
            label: format!("else · {round}"),
            loops: true,
        });
    }

    if let Some(to) = branch.yes.filter(|to| *to != i + 1) {
        arcs.push(Arc {
            from: i,
            to,
            label: "yes".into(),
            loops: false,
        });
    }
}

/// Columns the arcs take right of the titles.
pub(crate) fn arcs_width(arcs: &[Arc]) -> u16 {
    if arcs.is_empty() { 0 } else { 2 + 3 * arcs.len() as u16 }
}
