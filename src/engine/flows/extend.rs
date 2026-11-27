//! Kinds: a flow with `extends = "default"` only adds steps to the default pipeline. Its nodes go
//! `before` / `after` a node of the base (its id, else its step), else at the end.

use super::{Flow, Library, Node};

/// Every flow with `extends`: its base's nodes with its own in place, `extends` cleared. A base
/// that is missing or extends itself: an error, the flow keeps its own nodes.
pub(crate) fn resolve_kinds(lib: &mut Library) {
    for i in 0..lib.flows.len() {
        let Some(base) = lib.flows[i].extends.clone() else {
            continue;
        };

        let Some(found) = lib.flow(&base).filter(|found| found.extends.is_none()).cloned() else {
            let slug = lib.flows[i].slug.clone();

            lib.errors.push((
                format!("flow {slug}"),
                format!("extends {base}: 0 such flow (or it extends another)"),
            ));
            continue;
        };

        let kind = &mut lib.flows[i];

        kind.steps = merged(&found, &kind.steps);
        kind.extends = None;
    }
}

/// BASE's nodes with OWN inserted: each `before` / `after` its target, else at the end.
pub(crate) fn merged(base: &Flow, own: &[Node]) -> Vec<Node> {
    let mut nodes = base.steps.clone();

    for node in own {
        let target = |name: &str| {
            nodes
                .iter()
                .position(|existing| existing.id.as_deref() == Some(name) || existing.uses.as_deref() == Some(name))
        };

        let at = match (&node.before, &node.after) {
            (Some(name), _) => target(name),
            (None, Some(name)) => target(name).map(|i| i + 1),
            (None, None) => None,
        };

        let placed = Node {
            before: None,
            after: None,
            ..node.clone()
        };

        match at {
            Some(i) => nodes.insert(i, placed),
            None => nodes.push(placed),
        }
    }

    nodes
}
