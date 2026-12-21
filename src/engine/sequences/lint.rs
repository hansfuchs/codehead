//! Lint of a sequence's design: legal, yet it costs the owner a decision or ships unchecked.

use super::{Kind, Resolved, worker_above};

/// (node index, what to change) of NODES: an action with 0 check above it, a gate after a check
/// that asks on every run, an if whose else goes to a step that does not fix.
pub(crate) fn lint(nodes: &[Resolved]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut check: Option<&str> = None;

    for (i, node) in nodes.iter().enumerate() {
        match node.kind {
            Kind::Check => check = Some(&node.id),
            Kind::Action if check.is_none() => {
                out.push((
                    i,
                    "0 check above it: it ships what never ran · add `run = \"checks\"` above".into(),
                ));
            }
            Kind::Gate if node.skip.is_empty() && check.is_some() => {
                let id = check.unwrap_or_default();

                out.push((
                    i,
                    format!("asks on every run · `skip_when = {{ {id} = \"passed\" }}` asks only when red"),
                ));
            }
            Kind::If => out.extend(else_to_a_judge(nodes, i).map(|text| (i, text))),
            _ => {}
        }
    }

    out
}

/// The if at I sends its else to a verdict or guest step: that step judges or helps, 0 one fixes,
/// and the rounds burn.
fn else_to_a_judge(nodes: &[Resolved], i: usize) -> Option<String> {
    let (to, _) = nodes[i].branch.as_ref()?.otherwise?;
    let target = nodes.get(to)?;
    if !target.verdict && target.agent.is_empty() {
        return None;
    }

    let who = if target.verdict { "a reviewer" } else { "a guest" };
    let fix = worker_above(nodes, i).map_or("the step that does the work", |worker| nodes[worker].id.as_str());

    Some(format!("else → {}: {who} does not fix · else to {fix}", target.id))
}

#[cfg(test)]
#[path = "lint_tests.rs"]
mod tests;
