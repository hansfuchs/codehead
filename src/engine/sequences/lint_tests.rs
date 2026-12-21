use super::super::{Library, parse_sequence, resolve};
use super::lint;

fn linted(toml: &str) -> Vec<(usize, String)> {
    lint(&resolve(&parse_sequence("lint", toml).unwrap(), &Library::default()))
}

#[test]
fn an_action_without_a_check_and_a_gate_that_always_asks_say_what_to_change() {
    let found = linted(
        "name = \"lint\"\n[[step]]\ntext = \"work\"\n[[step]]\ndo = \"pr\"\n[[step]]\nid = \"built\"\nrun = \"checks\"\n[[step]]\nask = \"ship?\"\n",
    );

    assert_eq!(
        found,
        [
            (
                1,
                "0 check above it: it ships what never ran · add `run = \"checks\"` above".to_string()
            ),
            (
                3,
                "asks on every run · `skip_when = { built = \"passed\" }` asks only when red".to_string()
            ),
        ]
    );
}

#[test]
fn a_checked_action_behind_a_self_skipping_gate_is_clean() {
    let found = linted(
        "name = \"lint\"\n[[step]]\ntext = \"work\"\n[[step]]\nid = \"checks\"\nrun = \"checks\"\n[[step]]\nask = \"look?\"\nskip_when = { checks = \"passed\" }\n[[step]]\ndo = \"draft-pr\"\n",
    );

    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn an_else_back_to_the_reviewer_says_where_the_fix_happens() {
    let found = linted(
        "name = \"lint\"\n[[step]]\nid = \"implement\"\ntext = \"work\"\n[[step]]\nid = \"review\"\ntext = \"review\"\noutput = \"verdict\"\n[[step]]\nwhen = { review = \"pass\" }\nelse = { to = \"review\" }\n",
    );

    assert_eq!(
        found,
        [(
            2,
            "else → review: a reviewer does not fix · else to implement".to_string()
        )]
    );
}
