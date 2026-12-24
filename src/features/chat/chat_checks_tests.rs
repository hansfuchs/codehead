use super::*;

fn red(command: &str) -> Check {
    Check {
        command: command.into(),
        detail: "exit 1".into(),
        failed: true,
        key: 0,
        item: 0,
    }
}

#[test]
fn a_part_of_a_red_check_leaves_the_other_part_red() {
    let mut checks = [red("cargo clippy && cargo test")];

    assert!(!covers("cargo test", &checks[0].command));

    keep_the_rest(&mut checks, "cargo test");

    assert_eq!(checks[0].command, "cargo clippy");
    assert!(checks[0].failed);
    assert!(covers("cargo clippy", &checks[0].command));
}

#[test]
fn a_wider_run_covers_every_program() {
    assert!(covers(
        "cargo test && cargo clippy",
        "cargo clippy --all && cargo test --test tidy"
    ));
    assert!(!covers("cargo test --test tidy", "cargo test"));
}
