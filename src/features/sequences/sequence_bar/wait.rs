//! The question a waiting sequence asks the owner, and its choices.

use super::{Resolved, SequenceBar, SequenceState, Value, WAIT_TOOL, Wait, json};

/// A loop or a check at its max: (kind, question, choices).
fn limit_wait(
    wait: &Wait,
    node: Option<&Resolved>,
    step: &str,
    why: Option<&str>,
) -> (&'static str, String, Vec<(String, String)>) {
    let (kind, what) = match wait {
        Wait::LoopMax => ("loop", format!("“{step}” ran its max rounds")),
        Wait::Call => (
            "call",
            why.map_or_else(|| format!("“{step}” does not hold"), str::to_string),
        ),
        _ => ("check", format!("“{step}” failed its check 3 times")),
    };

    (kind, format!("{what}: 1 more round, or move on?"), choices(wait, node))
}

/// An action that could not go out: (kind, question, choices); the ship gate can be overridden.
fn action_wait(step: &str, why: &str) -> (&'static str, String, Vec<(String, String)>) {
    let mut options = choices(&Wait::Action, None);

    if why.starts_with("ship gate") {
        options.insert(1, ("open".into(), "open anyway · override, logged".into()));
    }

    ("action", format!("↑ {step}: {why}"), options)
}

/// Choices of wait W at node N: (choice sent, label).
fn choices(wait: &Wait, node: Option<&Resolved>) -> Vec<(String, String)> {
    match wait {
        Wait::Gate => gate_choices(node),
        Wait::LoopMax => vec![
            ("again".into(), "1 more round".into()),
            ("next".into(), "move on".into()),
        ],
        Wait::CheckMax | Wait::Call => vec![
            ("again".into(), "1 more round".into()),
            ("next".into(), "move on · override, logged".into()),
        ],
        Wait::Action => vec![
            ("again".into(), "try again".into()),
            ("next".into(), "skip the step".into()),
        ],
        Wait::Budget => vec![
            ("next".into(), "go on · no limit for the rest of the run".into()),
            ("stop".into(), "stop the sequence".into()),
        ],
    }
}

fn gate_choices(node: Option<&Resolved>) -> Vec<(String, String)> {
    let mut choices = vec![("approve".to_string(), "approve · go on".to_string())];

    if let Some(node) = node {
        for (key, _) in &node.edges {
            choices.push((key.clone(), key.clone()));
        }
    }

    choices
}

fn gate_choice(back: impl Fn(&str) -> String, choice: &str, label: &str) -> (String, String) {
    (choice.to_string(), format!("{label}{}", back(choice)))
}

pub(super) fn wait_ask_sequence_bar(bar: &SequenceBar) -> Option<crate::domain::chat::Ask> {
    let run = bar.state.as_ref()?;
    let wait = run.wait.as_ref()?;
    let node = bar.nodes.get(run.node);
    let step = node.map_or_else(|| format!("step {}", run.node + 1), |node| node.title.clone());

    let sequence = if run.title.is_empty() {
        run.sequence.clone()
    } else {
        run.title.clone()
    };

    // an outcome: where it goes back to
    let back = |choice: &str| {
        node.and_then(|node| node.edges.iter().find(|(key, _)| key == choice))
            .and_then(|(_, j)| bar.nodes.get(*j))
            .map_or_default(|target| format!(" · back to {}", target.title))
    };

    let (kind, question, options): (&str, String, Vec<(String, String)>) = match wait {
        Wait::Gate => {
            let choices: Vec<(String, String)> = choices(wait, node)
                .into_iter()
                .map(|(choice, label)| gate_choice(back, &choice, &label))
                .collect();

            ("gate", format!("gate after “{step}”: go on?"), choices)
        }
        Wait::LoopMax | Wait::CheckMax | Wait::Call => limit_wait(wait, node, &step, run.why.as_deref()),
        Wait::Action => action_wait(&step, run.why.as_deref().unwrap_or_default()),
        Wait::Budget => (
            "budget",
            format!("{}: go on with “{step}”?", run.why.as_deref().unwrap_or("over budget")),
            choices(wait, node),
        ),
    };

    let options_json: Vec<Value> = options
        .into_iter()
        .map(|(id, name)| json!({"id": id, "name": name, "kind": "flow"}))
        .collect();

    let mut input = json!({"question": question, "_options": options_json});
    let evidence = evidence(bar, run);

    if !evidence.is_empty() {
        input["evidence"] = evidence.into();
    }

    Some(crate::domain::chat::Ask {
        id: format!("flow:{}:{}:{}:{kind}", bar.agent, run.sequence, run.node),
        agent: format!("sequence {sequence} of {}", bar.agent),
        tool: WAIT_TOOL.into(),
        input,
        ts: run.node_started,
    })
}

/// What the owner decides on, as markdown rows in the run's order: each fact
/// (`✓ run checks · passed`), the blocking findings under the last verdict that failed. Empty:
/// 0 fact yet.
fn evidence(bar: &SequenceBar, run: &SequenceState) -> String {
    let facts: Vec<(&str, &str)> = bar
        .nodes
        .iter()
        .filter_map(|node| Some((node.title.as_str(), run.facts.get(&node.id)?.as_str())))
        .collect();
    let failed = facts.iter().rposition(|(_, fact)| *fact == "fail");
    let mut rows = Vec::new();

    for (at, (title, fact)) in facts.iter().enumerate() {
        let mark = match *fact {
            "passed" | "pass" => "✓",
            "skipped" => "–",
            _ => "✗",
        };

        rows.push(format!("- {mark} {title} · {fact}"));

        if failed == Some(at) {
            rows.extend(run.findings.iter().map(|finding| format!("  - {}", finding.line())));
        }
    }

    if failed.is_none() {
        rows.extend(run.findings.iter().map(|finding| format!("  - {}", finding.line())));
    }

    rows.join("\n")
}
