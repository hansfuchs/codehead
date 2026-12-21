use super::super::{Kind, Library, parse_sequence, render_sequence, resolve};

const LOOP: &str = r#"name = "review loop"
[[step]]
id = "implement"
text = "implement"
[[step]]
id = "review"
text = "review"
output = "verdict"
agent = "@bob"
[[step]]
id = "checks"
run = "checks"
[[step]]
id = "ok"
when = { review = "pass", checks = "passed" }
else = { to = "implement", max = 2 }
[[step]]
id = "ship"
ask = "ship it?"
"#;

#[test]
fn kinds_come_from_their_fields_and_save_as_written() {
    let sequence = parse_sequence("loop", LOOP).unwrap();
    let nodes = resolve(&sequence, &Library::default());
    let kinds: Vec<Kind> = nodes.iter().map(|node| node.kind).collect();
    let saved = render_sequence(&sequence).unwrap();

    assert_eq!(kinds, [Kind::Agent, Kind::Agent, Kind::Check, Kind::If, Kind::Gate]);
    assert!(nodes.iter().all(|node| node.errors.is_empty()), "{nodes:#?}");
    assert!(nodes[1].verdict && nodes[4].gate);
    assert_eq!((nodes[0].agent.as_str(), nodes[1].agent.as_str()), ("", "bob"));
    assert_eq!(
        nodes[3].title, "checks passed · review pass?",
        "an if without a label: its facts"
    );
    assert_eq!(
        (nodes[2].check.as_str(), nodes[4].text.as_str()),
        ("checks", "ship it?")
    );
    assert_eq!(
        nodes[3]
            .branch
            .as_ref()
            .map(|branch| (branch.when.clone(), branch.otherwise)),
        Some((vec![(2, "passed".into()), (1, "pass".into())], Some((0, 2))))
    );
    assert_eq!(parse_sequence("loop", &saved).unwrap(), sequence);
}

#[test]
fn bad_kinds_say_why() {
    let sequence = parse_sequence(
        "bad",
        r#"name = "bad"
[[step]]
run = "rm -rf /"
[[step]]
id = "work"
text = "work"
output = "mood"
yes = "work"
agent = "bob"
check = "just check"
[[step]]
id = "built"
run = "checks"
agent = "bob"
[[step]]
when = { work = "pass", gone = "pass", later = "passed", built = "pass" }
[[step]]
id = "later"
kind = "deploy"
[[step]]
do = "merge"
"#,
    )
    .unwrap();
    let errors: Vec<String> = resolve(&sequence, &Library::default())
        .into_iter()
        .flat_map(|node| node.errors)
        .collect();
    let all = errors.join("\n");

    assert!(all.contains("run \"rm -rf /\": a check step runs"), "{all}");
    assert!(all.contains("the 1st step is an agent's"), "{all}");
    assert!(all.contains("output mood: only `verdict`"), "{all}");
    assert!(all.contains("yes: only on an if step"), "{all}");
    assert!(all.contains("agent: only on an agent step"), "{all}");
    assert!(
        all.contains("check: not on a guest step; add a check step below"),
        "{all}"
    );
    assert!(all.contains("when gone: step not found"), "{all}");
    assert!(
        all.contains("when work: work has 0 fact (a check or a verdict step)"),
        "{all}"
    );
    assert!(all.contains("when later: a step above only"), "{all}");
    assert!(
        all.contains("when built = pass: built is a check: passed / failed"),
        "{all}"
    );
    assert!(all.contains("kind deploy: agent, check, if, gate or action"), "{all}");
    assert!(all.contains("do \"merge\": an action does pr, draft-pr"), "{all}");
}

#[test]
fn a_bad_skip_when_says_why() {
    let sequence = parse_sequence(
        "bad",
        r#"name = "bad"
[[step]]
text = "work"
[[step]]
id = "built"
run = "checks"
skip_when = { built = "passed" }
[[step]]
ask = "ship?"
skip_when = { built = "pass" }
"#,
    )
    .unwrap();
    let all = resolve(&sequence, &Library::default())
        .into_iter()
        .flat_map(|node| node.errors)
        .collect::<Vec<_>>()
        .join("\n");

    assert!(all.contains("skip_when: only on a gate step"), "{all}");
    assert!(
        all.contains("skip_when built = pass: built is a check: passed / failed"),
        "{all}"
    );
}

#[test]
fn fields_of_other_kinds_on_an_action_say_why_and_skip_when_alone_makes_a_gate() {
    let sequence = parse_sequence(
        "bad",
        r#"name = "bad"
[[step]]
id = "work"
text = "work"
[[step]]
id = "built"
run = "checks"
[[step]]
skip_when = { built = "passed" }
[[step]]
do = "pr"
agent = "@bob"
check = "cargo test"
gate = true
output = "verdict"
loop = { to = "work" }
"#,
    )
    .unwrap();
    let nodes = resolve(&sequence, &Library::default());
    let all = nodes[3].errors.join("\n");

    assert_eq!(nodes[2].kind, Kind::Gate);
    assert!(nodes[2].errors.is_empty(), "{:?}", nodes[2].errors);

    for field in [
        "agent: only on an agent step",
        "output: only on an agent step",
        "loop: only on an agent step",
    ] {
        assert!(all.contains(field), "{field} in {all}");
    }

    for field in ["check", "gate"] {
        assert!(
            all.contains(&format!("{field}: not on an action step")),
            "{field} in {all}"
        );
    }
}
