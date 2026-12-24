use super::super::run::{CHECK_MAX, Moved, SequenceState, Wait};
use super::super::step_message;
use super::super::{Library, Resolved, parse_sequence, resolve};
use super::{Arrive, Finding};

const LOOP: &str = r#"name = "review loop"
[[step]]
id = "implement"
text = "implement"
[[step]]
id = "review"
text = "review"
output = "verdict"
[[step]]
id = "checks"
run = "checks"
[[step]]
id = "ok"
label = "review passed?"
when = { review = "pass" }
else = { to = "implement", max = 2 }
[[step]]
id = "ship"
ask = "ship it?"
"#;

fn review_loop() -> (SequenceState, Vec<Resolved>) {
    let sequence = parse_sequence("loop", LOOP).unwrap();
    let nodes = resolve(&sequence, &Library::default());

    (SequenceState::new(&sequence, &Library::default(), 0, 0), nodes)
}

fn findings(count: u64) -> Vec<Finding> {
    (1..=count)
        .map(|line| Finding {
            file: "src/a.rs".into(),
            line,
            text: format!("bug {line}"),
        })
        .collect()
}

/// Implement, a review with VERDICT (fail, blocking findings), the check passes: where the if sends it.
fn round(state: &mut SequenceState, nodes: &[Resolved], verdict: (bool, u64)) -> Arrive {
    let mut log = Vec::new();

    state.step_done(nodes, false, false, 1);
    state.record_verdict(nodes, verdict.0, findings(verdict.1));
    state.step_done(nodes, false, false, 2);
    assert_eq!(state.arrive(nodes, 3, &mut log), Arrive::Check);
    state.check_passed(nodes, 4);

    state.arrive(nodes, 5, &mut log)
}

#[test]
fn a_failed_verdict_goes_back_until_the_else_max_then_the_owner_calls() {
    let (mut state, nodes) = review_loop();

    assert_eq!(round(&mut state, &nodes, (true, 3)), Arrive::Agent);
    assert_eq!(state.node, 0, "else: back to implement");
    assert_eq!(round(&mut state, &nodes, (true, 2)), Arrive::Agent);
    assert_eq!(round(&mut state, &nodes, (true, 1)), Arrive::Wait(Wait::Call));
    assert_eq!(
        state.why.as_deref(),
        Some("review passed?: review fail (1 blocking) · after 2/2 rounds")
    );

    let moved = state.answer(&nodes, "next", 6).unwrap();
    let past = state.history.last().unwrap().how.clone();

    assert_eq!((moved, past.as_str()), (Moved::To(4), "yes · overridden by the owner"));
    assert_eq!(state.arrive(&nodes, 7, &mut Vec::new()), Arrive::Wait(Wait::Gate));
}

#[test]
fn the_owners_extra_round_counts_above_the_max() {
    let (mut state, nodes) = review_loop();

    round(&mut state, &nodes, (true, 4));
    round(&mut state, &nodes, (true, 3));
    round(&mut state, &nodes, (true, 2));
    state.answer(&nodes, "again", 6).unwrap();
    let message = step_message("review loop", &nodes, state.node, &state, None);

    assert!(
        message.contains("· round 3 (max 2, the owner's extra round) of review passed?]"),
        "{message}"
    );
    assert_eq!(round(&mut state, &nodes, (true, 1)), Arrive::Wait(Wait::Call));
    assert_eq!(
        state.why.as_deref(),
        Some("review passed?: review fail (1 blocking) · after 3 rounds (max 2)")
    );
}

#[test]
fn a_step_sent_back_gets_the_round_and_its_findings_not_its_text() {
    let (mut state, nodes) = review_loop();

    round(&mut state, &nodes, (true, 2));

    let message = step_message("review loop", &nodes, state.node, &state, None);

    assert!(
        message.starts_with("[codehead sequence: review loop · step 1/5: implement · round 1/2 of review passed?]"),
        "{message}"
    );
    assert!(
        message.contains("review passed? does not hold yet: review fail (2 blocking)."),
        "{message}"
    );
    assert!(message.contains("- src/a.rs:1 bug 1\n- src/a.rs:2 bug 2"), "{message}");

    state.step_done(&nodes, false, false, 6);

    let review = step_message("review loop", &nodes, state.node, &state, None);

    assert!(
        review.contains("`findings` ([{file, line, blocking, text}])"),
        "{review}"
    );
}

#[test]
fn a_round_whose_blocking_findings_did_not_go_down_ends_the_loop_early() {
    let (mut state, nodes) = review_loop();

    assert_eq!(round(&mut state, &nodes, (true, 2)), Arrive::Agent);
    assert_eq!(round(&mut state, &nodes, (true, 2)), Arrive::Wait(Wait::Call));
    assert_eq!(
        state.why.as_deref(),
        Some("review passed?: review fail (2 blocking) · blocking findings did not go down (2 → 2)")
    );
    assert_eq!(state.findings.len(), 2, "the owner's call lists them");
    assert_eq!(state.answer(&nodes, "again", 6).unwrap(), Moved::To(0));
    assert_eq!(state.retry.as_deref(), Some("ok"));
}

#[test]
fn a_fail_with_0_blocking_finding_is_a_pass() {
    let (mut state, nodes) = review_loop();

    assert_eq!(round(&mut state, &nodes, (true, 0)), Arrive::Wait(Wait::Gate));
    assert_eq!(state.facts["review"], "pass");
    assert_eq!(state.answer(&nodes, "approve", 6).unwrap(), Moved::Finished);
}

#[test]
fn a_step_the_owner_skipped_counts_as_held() {
    let (mut state, nodes) = review_loop();
    let mut log = Vec::new();

    state.step_done(&nodes, false, false, 1);
    state.skip(&nodes, 2);
    state.check_passed(&nodes, 3);

    assert_eq!(state.arrive(&nodes, 4, &mut log), Arrive::Wait(Wait::Gate));
    assert_eq!(log, ["◇ review passed?: yes · review: skipped by the owner"]);
}

#[test]
fn an_if_with_0_else_says_so() {
    let sequence = parse_sequence(
        "no else",
        "name = \"no else\"\n[[step]]\nid = \"review\"\ntext = \"review\"\noutput = \"verdict\"\n[[step]]\nwhen = { review = \"pass\" }\n",
    )
    .unwrap();
    let nodes = resolve(&sequence, &Library::default());
    let mut state = SequenceState::new(&sequence, &Library::default(), 0, 0);

    state.record_verdict(&nodes, true, findings(1));
    state.step_done(&nodes, false, false, 1);

    assert_eq!(state.arrive(&nodes, 2, &mut Vec::new()), Arrive::Wait(Wait::Call));
    assert_eq!(
        state.why.as_deref(),
        Some("review pass?: review fail (1 blocking) · 0 else")
    );
}

#[test]
fn a_failed_check_step_goes_back_to_the_fixer_not_the_reviewer_then_the_owner() {
    let (mut state, nodes) = review_loop();

    state.node = 2;

    for fails in 1..CHECK_MAX {
        assert_eq!(state.check_failed(&nodes, 1), Ok(fails));
        assert_eq!(state.node, 0, "back to implement, past the verdict step");

        state.node = 2;
    }

    assert_eq!(state.check_failed(&nodes, 2), Err(Wait::CheckMax));
    assert_eq!(state.facts["checks"], "failed");
    assert_eq!(state.answer(&nodes, "again", 3).unwrap(), Moved::To(0));
}

const SELF_SKIPPING: &str = r#"name = "ship when green"
[[step]]
id = "implement"
text = "implement"
[[step]]
id = "checks"
run = "checks"
[[step]]
id = "look"
ask = "look before the PR?"
skip_when = { checks = "passed" }
[[step]]
id = "pr"
do = "draft-pr"
"#;

fn self_skipping() -> (SequenceState, Vec<Resolved>) {
    let sequence = parse_sequence("green", SELF_SKIPPING).unwrap();
    let nodes = resolve(&sequence, &Library::default());

    (SequenceState::new(&sequence, &Library::default(), 0, 0), nodes)
}

#[test]
fn a_gate_skips_itself_when_its_facts_hold() {
    let (mut state, nodes) = self_skipping();
    let mut log = Vec::new();

    state.step_done(&nodes, false, false, 1);
    state.check_passed(&nodes, 2);

    assert_eq!(state.arrive(&nodes, 3, &mut log), Arrive::Agent);
    assert_eq!(state.node, 3, "on to the action");
    assert_eq!(log, ["■ look before the PR?: skipped · checks passed"]);
    assert_eq!(nodes[3].title, "open a draft PR");
}

#[test]
fn a_gate_waits_when_a_fact_was_skipped_by_the_owner() {
    let (mut state, nodes) = self_skipping();

    state.step_done(&nodes, false, false, 1);
    state.skip(&nodes, 2);

    assert_eq!(state.arrive(&nodes, 3, &mut Vec::new()), Arrive::Wait(Wait::Gate));
}

const MINUTE: u64 = 60_000;

fn budgeted(toml: &str) -> (SequenceState, Vec<Resolved>) {
    let sequence = parse_sequence("t", toml).unwrap();
    let nodes = resolve(&sequence, &Library::default());

    (SequenceState::new(&sequence, &Library::default(), 0, 0), nodes)
}

#[test]
fn past_its_budget_the_next_step_waits_on_the_owner_unsent() {
    let (mut state, nodes) = budgeted(
        "name = \"t\"\nbudget_minutes = 1\n[[step]]\ntext = \"a\"\n[[step]]\ntext = \"b\"\n[[step]]\ntext = \"c\"\n",
    );
    let mut log = Vec::new();

    state.step_done(&nodes, false, false, 30_000);
    let in_budget = state.arrive(&nodes, 30_000, &mut log);

    state.step_done(&nodes, false, false, 61_000);
    let over = state.arrive(&nodes, 61_000, &mut log);
    let why = state.why.clone();
    let wrong = state.answer(&nodes, "again", 62_000);
    let go_on = state.answer(&nodes, "next", 62_000);
    let no_limit = state.arrive(&nodes, 62_000, &mut log);

    assert_eq!(in_budget, Arrive::Agent);
    assert_eq!(over, Arrive::Wait(Wait::Budget));
    assert_eq!(why.as_deref(), Some("the run took 1 of its 1 min · 2 of 3 steps done"));
    assert!(wrong.is_err());
    assert_eq!((go_on, no_limit), (Ok(Moved::To(2)), Arrive::Agent));
}

#[test]
fn the_owners_wait_is_no_working_time() {
    let (mut state, nodes) =
        budgeted("name = \"t\"\nbudget_minutes = 90\n[[step]]\ntext = \"a\"\ngate = true\n[[step]]\ntext = \"b\"\n");

    // 10 min of work, then the gate waits overnight
    let gate = state.step_done(&nodes, false, false, 10 * MINUTE);
    let approved = state.answer(&nodes, "approve", 10 * MINUTE + 12 * 60 * MINUTE);
    let arrived = state.arrive(&nodes, 10 * MINUTE + 12 * 60 * MINUTE, &mut Vec::new());

    assert_eq!(gate, Moved::Wait(Wait::Gate));
    assert_eq!((approved, arrived), (Ok(Moved::To(1)), Arrive::Agent));
    assert_eq!(state.used_ms(10 * MINUTE + 12 * 60 * MINUTE), 10 * MINUTE);
}

#[test]
fn a_loop_round_past_the_budget_waits_before_the_next_round_goes_out() {
    let (mut state, nodes) = review_loop();

    round(&mut state, &nodes, (true, 3));
    state.budget_ms = 5;
    let tripped = round(&mut state, &nodes, (true, 2));

    assert_eq!(tripped, Arrive::Wait(Wait::Budget));
    assert_eq!(state.node, 3, "at the if: round 3 of implement is not sent");
}

#[test]
fn stop_past_the_budget_ends_the_run_as_stopped() {
    let (mut state, nodes) =
        budgeted("name = \"t\"\nbudget_minutes = 1\n[[step]]\ntext = \"a\"\n[[step]]\ntext = \"b\"\n");

    state.step_done(&nodes, false, false, 90_000);
    state.arrive(&nodes, 90_000, &mut Vec::new());
    let stopped = state.answer(&nodes, "stop", 90_000);

    assert_eq!(stopped, Ok(Moved::Finished));
    assert_eq!(
        (state.finished, state.history.last().unwrap().how.as_str()),
        (true, "stopped")
    );
}

/// A misspelled fact never holds: the gate asks, the if goes to the owner without an else round.
#[test]
fn a_fact_of_a_missing_step_never_holds() {
    let parsed = |text: &str| {
        let sequence = parse_sequence("typo", text).unwrap();
        let nodes = resolve(&sequence, &Library::default());

        (SequenceState::new(&sequence, &Library::default(), 0, 0), nodes)
    };

    let (mut gate, gate_nodes) = parsed(&SELF_SKIPPING.replace("{ checks = ", "{ chekcs = "));
    let (mut decider, if_nodes) = parsed(&LOOP.replace("{ review = ", "{ reveiw = "));

    gate.step_done(&gate_nodes, false, false, 1);
    gate.check_passed(&gate_nodes, 2);

    assert_eq!(gate.arrive(&gate_nodes, 3, &mut Vec::new()), Arrive::Wait(Wait::Gate));
    assert_eq!(round(&mut decider, &if_nodes, (false, 0)), Arrive::Wait(Wait::Call));
    assert_eq!(
        decider.why.as_deref(),
        Some("review passed?: its `when` names a step that is not there")
    );
}

/// The owner moves on from a red check: the if below reads it as held, as after a skip.
#[test]
fn an_overridden_check_counts_as_held() {
    let text = LOOP.replace("{ review = \"pass\" }", "{ checks = \"passed\" }");
    let sequence = parse_sequence("checked", &text).unwrap();
    let nodes = resolve(&sequence, &Library::default());
    let mut state = SequenceState::new(&sequence, &Library::default(), 2, 0);

    state.fails.insert("checks".into(), CHECK_MAX - 1);

    assert_eq!(state.check_failed(&nodes, 1), Err(Wait::CheckMax));

    state.answer(&nodes, "next", 2).unwrap();
    state.arrive(&nodes, 3, &mut Vec::new());

    assert_eq!(state.node, 4);
}
