//! A new step of a kind with defaults that run as they are: an if and a gate read the check above.

use std::collections::BTreeMap;

use super::{Kind, Kinds, Library, Node, Sequence, kinds::Else, node_ids, resolve, save::free, worker_above};

/// A node of KIND to insert at AT of SEQUENCE; each node it reads gets a fixed id. Err: an if
/// with 0 check or verdict above it (it would read nothing), and the fix.
pub(crate) fn kind_node(kind: Kind, sequence: &mut Sequence, lib: &Library, at: usize) -> Result<Node, String> {
    let nodes = resolve(sequence, lib);
    let above = |matches: &dyn Fn(&super::Resolved) -> bool| nodes[..at.min(nodes.len())].iter().rposition(matches);
    let check = above(&|node| node.kind == Kind::Check);
    let verdict = above(&|node| node.verdict);

    let kinds = match kind {
        Kind::Agent => Kinds::default(),
        Kind::Check => Kinds {
            run: Some("checks".to_string()),
            ..Default::default()
        },
        Kind::If if check.is_none() && verdict.is_none() => {
            return Err("an if reads a check or a verdict step: add one above".to_string());
        }
        Kind::If => {
            let mut when = facts(sequence, check, "passed");

            when.extend(facts(sequence, verdict, "pass"));

            Kinds {
                when: Some(when),
                otherwise: worker_above(&nodes, at).map(|i| Else {
                    to: pin(sequence, i),
                    max: 3,
                }),
                ..Default::default()
            }
        }
        Kind::Gate => Kinds {
            ask: Some("look before it goes on?".to_string()),
            skip_when: check.map(|_| facts(sequence, check, "passed")),
            ..Default::default()
        },
        Kind::Action => Kinds {
            act: Some("draft-pr".to_string()),
            ..Default::default()
        },
    };

    let ids = node_ids(sequence);
    let id = (kind == Kind::Check).then(|| free("checks", |id| ids.iter().any(|taken| taken == id)));

    Ok(Node {
        id,
        kinds,
        ..Default::default()
    })
}

fn facts(sequence: &mut Sequence, at: Option<usize>, fact: &str) -> BTreeMap<String, String> {
    at.map(|i| (pin(sequence, i), fact.to_string())).into_iter().collect()
}

/// Node I's id, fixed in the file: a node inserted above it cannot shift it.
fn pin(sequence: &mut Sequence, i: usize) -> String {
    let id = node_ids(sequence).swap_remove(i);
    let node = &mut sequence.steps[i];

    if node.id.is_none() && node.uses.as_deref() != Some(id.as_str()) {
        node.id = Some(id.clone());
    }

    id
}

#[cfg(test)]
#[path = "blank_tests.rs"]
mod tests;
