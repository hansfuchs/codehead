use super::{Space, meet, tool_reaches};

fn space(id: &str, mcp: &[&str]) -> Space {
    Space {
        id: id.into(),
        name: id.into(),
        mcp: mcp.iter().map(|name| (*name).to_string()).collect(),
        ..Space::default()
    }
}

#[test]
fn meet_takes_the_same_space_and_lets_0_space_through() {
    let cases = [
        (Some("work"), Some("work"), true),
        (Some("work"), Some("personal"), false),
        (Some("personal"), Some("work"), false),
        (None, Some("work"), true),
        (Some("work"), None, true),
        (None, None, true),
    ];

    let wrong: Vec<_> = cases
        .iter()
        .filter(|(one, other, meets)| meet(*one, *other) != *meets)
        .collect();

    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn tool_reaches_the_threads_of_its_spaces_only() {
    let spaces = [
        space("work", &["jira", "linear"]),
        space("personal", &["notion", "linear"]),
    ];

    let cases = [
        ("jira", Some("work"), true),
        ("jira", Some("personal"), false),
        ("notion", Some("work"), false),
        ("linear", Some("work"), true),
        ("linear", Some("personal"), true),
        ("github", Some("personal"), true),
        ("jira", None, true),
    ];

    let wrong: Vec<_> = cases
        .iter()
        .filter(|(name, space, reaches)| tool_reaches(&spaces, name, *space) != *reaches)
        .collect();

    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn tool_reaches_every_thread_without_spaces() {
    assert!(tool_reaches(&[], "jira", Some("work")));
}
