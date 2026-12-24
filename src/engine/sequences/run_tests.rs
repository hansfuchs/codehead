use super::super::message::outline;
use super::*;
use crate::engine::sequences::{Library, parse_sequence, resolve, step_message, warnings};

fn sample_sequence() -> (Sequence, Vec<Resolved>) {
    let sequence = parse_sequence(
        "t",
        r#"name = "t"
[[step]]
id = "plan"
text = "plan it, then `flow` op step"
[[step]]
text = "approve"
gate = { changes = "plan" }
[[step]]
id = "review"
text = "review"
[[step]]
text = "address"
loop = { to = "review", until = "0 findings", max = 2 }
[[step]]
text = "report"
"#,
    )
    .unwrap();
    let nodes = resolve(&sequence, &Library::default());

    (sequence, nodes)
}

#[test]
fn gates_wait_and_outcomes_pick_the_edge() {
    crate::engine::sequences::fixtures::install();

    let (sequence, nodes) = sample_sequence();
    let mut state = SequenceState::new(&sequence, &Library::default(), 0, 0);

    assert_eq!(state.step_done(&nodes, false, false, 1), Moved::To(1));
    assert_eq!(state.step_done(&nodes, false, false, 2), Moved::Wait(Wait::Gate));

    // a 2nd report while waiting: still waiting
    assert_eq!(state.step_done(&nodes, false, false, 3), Moved::Wait(Wait::Gate));
    assert_eq!(state.answer(&nodes, "changes", 4).unwrap(), Moved::To(0));
    assert!(state.answer(&nodes, "approve", 5).is_err(), "0 wait: 0 answer");

    state.step_done(&nodes, false, false, 6);
    state.step_done(&nodes, false, false, 7);

    assert_eq!(state.answer(&nodes, "approve", 8).unwrap(), Moved::To(2));

    // an autopilot agent passes a gate itself
    let mut passing = state.clone();

    passing.node = 1;

    assert_eq!(passing.step_done(&nodes, false, true, 9), Moved::To(2));
    assert_eq!(passing.history.last().unwrap().how, "passed by agent");
}

#[test]
fn loops_go_back_until_max_then_move_on() {
    crate::engine::sequences::fixtures::install();

    let (sequence, nodes) = sample_sequence();
    let mut state = SequenceState::new(&sequence, &Library::default(), 3, 0);

    // round 1 → back to review
    assert_eq!(state.step_done(&nodes, true, false, 1), Moved::To(2));

    state.step_done(&nodes, false, false, 2);

    // round 2 = max: the sequence goes on by itself, 0 owner wait
    assert_eq!(state.step_done(&nodes, true, false, 3), Moved::To(4));
    assert_eq!(state.wait, None);
    assert_eq!(state.history.last().unwrap().how, "loop max, moved on");
    assert_eq!(state.step_done(&nodes, false, false, 4), Moved::Finished);
    assert!(state.finished);
    assert!(outline(&nodes, &state).contains("[loop → 3, max 2]"));
}

#[test]
fn step_messages_say_how_to_report() {
    crate::engine::sequences::fixtures::install();

    let (sequence, nodes) = sample_sequence();
    let state = SequenceState::new(&sequence, &Library::default(), 3, 0);
    let message = step_message("t", &nodes, 3, &state, Some("the task"));

    let first = step_message("t", &nodes, 0, &state, None);

    assert!(message.starts_with("[codehead sequence: t · step 4/5: address]"));
    assert!(first.contains("plan it, then `sequence` op step"));
    assert!(message.contains("round 1/2") && message.contains("`again: true`") && message.ends_with("the task"));
    assert_eq!(
        warnings(&nodes, "ada", &[], std::path::Path::new("/tmp")),
        [] as [(usize, std::string::String); 0]
    );
}

/// An old `thread.json` sequence: its role map is ignored, a `role` wait reads as 0 wait.
#[test]
fn an_old_state_with_roles_and_a_role_wait_loads() {
    crate::engine::sequences::fixtures::install();

    let state: SequenceState = serde_json::from_str(r#"{"flow":"chore","title":"chore","node":1,"roles":{"lead":"ada","reviewer":"zed"},"wait":{"kind":"role","role":"reviewer"}}"#).unwrap();

    assert_eq!((state.node, state.wait), (1, None));

    let state: SequenceState =
        serde_json::from_str(r#"{"flow":"chore","title":"chore","node":1,"wait":{"kind":"gate"}}"#).unwrap();

    assert_eq!(state.wait, Some(Wait::Gate));
}

/// A loop that ended starts from 0 rounds when a later gate sends the run back above it.
#[test]
fn a_loop_gets_all_its_rounds_again_on_a_2nd_pass() {
    let (sequence, nodes) = sample_sequence();
    let mut state = SequenceState::new(&sequence, &Library::default(), 3, 0);

    state.step_done(&nodes, true, false, 1);
    state.jump(&nodes, 3, 2).unwrap();
    state.step_done(&nodes, true, false, 3);
    state.jump(&nodes, 3, 4).unwrap();

    assert_eq!(state.step_done(&nodes, true, false, 5), Moved::To(2));
}

#[test]
fn a_gate_with_a_loop_asks_the_owner_at_the_loops_max() {
    let sequence = parse_sequence(
        "t",
        "name = \"t\"\n[[step]]\nid = \"a\"\ntext = \"a\"\n[[step]]\ntext = \"b\"\ngate = true\nloop = { to = \"a\", until = \"ok\", max = 2 }\n[[step]]\ntext = \"c\"\n",
    )
    .unwrap();
    let nodes = resolve(&sequence, &Library::default());
    let mut state = SequenceState::new(&sequence, &Library::default(), 1, 0);

    assert_eq!(state.step_done(&nodes, true, false, 1), Moved::To(0));

    state.step_done(&nodes, false, false, 2);

    assert_eq!(state.step_done(&nodes, true, false, 3), Moved::Wait(Wait::Gate));
}

/// The owner's skip or jump ends a check and a wait too.
#[test]
fn skip_and_jump_end_the_check_and_keep_the_wait_out_of_the_budget() {
    let (sequence, nodes) = sample_sequence();
    let mut skipped = SequenceState::new(&sequence, &Library::default(), 1, 0);

    skipped.checking = true;
    skipped.step_done(&nodes, false, false, 10);

    let mut jumped = skipped.clone();

    skipped.skip(&nodes, 1_000);
    jumped.jump(&nodes, 0, 1_000).unwrap();

    assert_eq!((skipped.checking, skipped.used_ms(1_000)), (false, 10));
    assert_eq!((jumped.checking, jumped.used_ms(1_000)), (false, 10));
}
