//! What a sequence needs of its agent: skills, MCP servers, a harness.

use std::collections::BTreeMap;

use super::Resolved;

/// Problems of the nodes for AGENT (the sequence's agent): needs their agent lacks (a guest's own
/// for its steps), a guest not in the roster, node errors. (node index, text). DIR: the work dir
/// (skills of the project).
pub(crate) fn warnings(
    nodes: &[Resolved],
    agent: &str,
    roster: &[crate::engine::roster::Agent],
    dir: &std::path::Path,
) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut skills: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for (i, node) in nodes.iter().enumerate() {
        for error in &node.errors {
            out.push((i, error.clone()));
        }

        let runner = if node.agent.is_empty() {
            agent
        } else {
            node.agent.as_str()
        };

        let found = roster.iter().find(|candidate| candidate.name == runner);

        if found.is_none() && runner != agent {
            let names: Vec<&str> = roster.iter().map(|candidate| candidate.name.as_str()).collect();

            out.push((
                i,
                format!(
                    "@{runner}: 0 such agent in the roster ({}) · runs on @{agent}",
                    names.join(", ")
                ),
            ));
        }

        let Some(roster_agent) = found else { continue };

        for need in &node.needs {
            let (key, value) = need.split_once(':').unwrap_or(("skill", need));

            let ok = match key {
                "skill" => has_skill(dir, &mut skills, roster_agent, value),
                "mcp" => roster_agent.mcp.iter().any(|server| server == value),
                "harness" => roster_agent.harness.split('/').next() == Some(value),
                _ => true,
            };

            append_warning(runner, &mut out, i, roster_agent, key, value, ok);
        }
    }

    out
}

fn append_warning(
    agent: &str,
    out: &mut Vec<(usize, String)>,
    i: usize,
    roster_agent: &crate::engine::roster::Agent,
    key: &str,
    value: &str,
    ok: bool,
) {
    if !ok {
        out.push((i, format!("@{agent} ({}): 0 {key} {value}", roster_agent.harness)));
    }
}

fn has_skill(
    dir: &std::path::Path,
    skills: &mut BTreeMap<String, Vec<String>>,
    roster_agent: &crate::engine::roster::Agent,
    value: &str,
) -> bool {
    if roster_agent.skills.is_empty() {
        let harness = roster_agent.harness.split('/').next().unwrap_or_default().to_string();

        let list = skills.entry(harness.clone()).or_insert_with(|| {
            crate::infra::skills::load(std::slice::from_ref(&harness), dir)
                .into_iter()
                .map(|skill| skill.name)
                .collect()
        });

        list.iter()
            .any(|skill| skill == value || skill.ends_with(&format!(":{value}")))
    } else {
        roster_agent
            .skills
            .iter()
            .any(|skill| skill == value || skill.ends_with(&format!(":{value}")))
    }
}
