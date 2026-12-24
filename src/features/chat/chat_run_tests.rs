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

/// 0 effects logged: the row's diff follows its calls, also after a draw between them.
#[test]
fn the_diff_of_a_row_follows_its_calls() {
    let edit = |id: &str, new: &str| {
        Call::new(
            id,
            "Edit",
            &serde_json::json!({"file_path": "a.rs", "old_string": "x", "new_string": new}),
            1,
        )
    };

    let mut run = Run::new(
        "ada",
        1,
        crate::domain::outcome::class("Edit", &serde_json::json!({"file_path": "a.rs"})),
        1,
    );
    let added = |run: &Run| run.patch("").iter().flat_map(|file| &file.hunks).count();

    run.push(edit("1", "one"));

    assert_eq!(added(&run), 1);

    run.push(edit("2", "two"));

    assert_eq!(added(&run), 2);

    run.calls[1].finish(false, "no match", 2);
    run.ended(2);

    assert_eq!(added(&run), 1);
}
