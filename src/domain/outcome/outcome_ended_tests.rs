use super::{Ended, by_harness, is_plain, of_checks};
use crate::{domain::outcome::checks, engine::store::effect::Ran};

fn ran(line: &str, code: i32) -> Ran {
    Ran {
        words: line.split(' ').map(String::from).collect(),
        code: Some(code),
        ..Ran::default()
    }
}

#[test]
fn a_pipe_hides_the_exit_code() {
    assert!(is_plain("cd web && cargo test 2>&1"));
    assert!(is_plain("rg 'a|b' src"));
    assert!(!is_plain("cargo test | tail"));
    assert!(!is_plain("cargo test; echo done"));

    assert_eq!(by_harness("cargo test", true, "ok"), Ended::Code(0));
    assert_eq!(by_harness("cargo test | tail", true, "3 failed"), Ended::Unseen);
    assert_eq!(by_harness("cargo test", false, "Exit code 101\nno"), Ended::Code(101));
}

#[test]
fn who_stopped_a_call_is_not_an_exit_code() {
    assert_eq!(
        by_harness("just perf", false, "Command timed out after 2m 0.0s"),
        Ended::Timeout(120)
    );
    assert_eq!(
        by_harness(
            "git checkout .",
            false,
            "Permission for this action was denied by the classifier"
        ),
        Ended::Denied("auto mode")
    );
    assert_eq!(by_harness("", false, "No such file"), Ended::Failed);

    // the program's own words
    assert_eq!(
        by_harness("cargo test", true, "test net timed out after 30s"),
        Ended::Code(0)
    );
    assert_eq!(
        by_harness("cargo test", false, "Exit code 1\ntest net timed out after 30s"),
        Ended::Code(1)
    );
}

#[test]
fn the_stand_in_settles_what_a_pipe_hid() {
    let checks = checks("cargo clippy | tail; cargo test | tail");

    assert_eq!(
        of_checks(&checks, &[ran("cargo clippy", 0)], Ended::Unseen),
        Ended::Unseen
    );
    assert_eq!(
        of_checks(&checks, &[ran("cargo clippy", 0), ran("cargo test", 0)], Ended::Unseen),
        Ended::Code(0)
    );
    assert_eq!(
        of_checks(
            &checks,
            &[ran("cargo clippy", 0), ran("cargo test", 101)],
            Ended::Unseen
        ),
        Ended::Code(101)
    );
}
