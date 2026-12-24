//! Kinds: a sequence with `extends` only adds steps to its base, `before` / `after` a node of it, else at the end.

use super::{Library, Node, Sequence};

/// Puts the base's nodes into every sequence with `extends`. A missing base is an error, it keeps its own nodes.
pub(crate) fn resolve_kinds(lib: &mut Library) {
    for i in 0..lib.sequences.len() {
        let Some(base) = lib.sequences[i].extends.clone() else {
            continue;
        };

        let Some(found) = lib.sequence(&base).filter(|found| found.extends.is_none()).cloned() else {
            let slug = lib.sequences[i].slug.clone();

            lib.errors.push((
                format!("sequence {slug}"),
                format!("extends {base}: 0 such sequence (or it extends another)"),
            ));
            continue;
        };

        let kind = &mut lib.sequences[i];

        kind.steps = merged(&found, &kind.steps);
        kind.extends = None;
    }
}

/// BASE's nodes with OWN inserted: each `before` / `after` its target, else at the end.
pub(crate) fn merged(base: &Sequence, own: &[Node]) -> Vec<Node> {
    let mut nodes = base.steps.clone();

    // per node: the `after` it came in by, so the next one with the same `after` goes behind it
    let mut behind: Vec<Option<&str>> = vec![None; nodes.len()];

    for node in own {
        let target = |name: &str| {
            nodes
                .iter()
                .position(|existing| existing.id.as_deref() == Some(name) || existing.uses.as_deref() == Some(name))
        };

        let at = match (&node.before, &node.after) {
            (Some(name), _) => target(name),
            (None, Some(name)) => target(name).map(|i| {
                let same = behind[i + 1..]
                    .iter()
                    .take_while(|after| **after == Some(name.as_str()));

                i + 1 + same.count()
            }),
            (None, None) => None,
        }
        .unwrap_or(nodes.len());
        let after = node.after.as_deref().filter(|_| node.before.is_none());

        let placed = Node {
            before: None,
            after: None,
            ..node.clone()
        };

        nodes.insert(at, placed);
        behind.insert(at, after);
    }

    nodes
}
