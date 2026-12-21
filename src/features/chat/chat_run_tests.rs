use super::*;
use crate::domain::outcome::class;
use serde_json::json;

fn bash(command: &str) -> Call {
    Call::new("c1", "Bash", &json!({ "command": command }), 1_000)
}

#[test]
fn the_line_of_the_harness_is_no_output() {
    let mut call = bash("cargo test");

    call.finish(false, "Exit code 101\nfirst\nsecond", 3_000);

    assert_eq!(call.logged(), "first\nsecond");
    assert_eq!(call.ended(), &Ended::Code(101));
}

#[test]
fn calls_side_by_side_count_once() {
    let input = json!({"command": "ls"});
    let mut run = Run::new("ada", 1, class("Bash", &input), 1_000);

    for (start, end) in [(1_000, 5_000), (2_000, 4_000), (9_000, 10_000)] {
        let mut call = Call::new("c", "Bash", &input, start);

        call.finish(true, "", end);
        run.calls.push(call);
    }

    assert_eq!(run.millis(20_000), 5_000);

    run.calls.push(Call::new("c", "Bash", &input, 18_000));

    assert_eq!(run.millis(20_000), 7_000, "a running one counts until now");
}
