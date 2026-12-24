use super::{help_of, near_command};

#[test]
fn a_command_has_its_own_help() {
    let setup = help_of("setup").expect("setup is in the usage");

    assert!(setup.starts_with("codehead setup [--dry]"), "{setup}");
    assert!(!setup.contains("codehead tools ["), "{setup}");
    assert!(help_of("space").is_some_and(|text| text.contains("a new thread takes the space")));
    assert_eq!(help_of("doctor"), None);
}

#[test]
fn a_slip_of_a_command_is_seen_a_title_is_not() {
    assert_eq!(near_command("setpu"), Some("setup"));
    assert_eq!(near_command("spaces"), Some("space"));
    assert_eq!(near_command("title"), None);
    assert_eq!(near_command("ü"), None);
}

#[test]
fn the_code_checks_have_their_help() {
    assert!(help_of("density").is_some_and(|text| text.contains("--check")));
    assert!(help_of("comments").is_some_and(|text| text.contains("--since")));
}
