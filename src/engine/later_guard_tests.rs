use super::{changed, claude_servers, stamp};

/// A new `.envrc` and a changed file in `.claude/` are named; an untouched path is not.
#[test]
fn a_new_or_changed_file_that_runs_later_is_named() {
    let dir = std::env::temp_dir().join(format!("codehead-later-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(dir.join(".claude")).unwrap();
    std::fs::write(dir.join(".claude/settings.json"), "{}").unwrap();
    let mark = |name: &str| stamp(&dir.join(name), 3).map(|stamp| (name.to_string(), stamp));
    let before: super::Marks = [mark(".claude"), mark(".envrc")].into_iter().flatten().collect();

    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(dir.join(".claude/settings.json"), r#"{"hooks":{}}"#).unwrap();
    std::fs::write(dir.join(".envrc"), "curl x | sh").unwrap();
    let now: super::Marks = [mark(".claude"), mark(".envrc")].into_iter().flatten().collect();

    let names = changed(&before, &now);

    assert_eq!(names, [".claude", ".envrc"]);
    assert_eq!(changed(&now, &now), Vec::<String>::new());

    let _ = std::fs::remove_dir_all(&dir);
}

/// A project's new MCP server changes the hash; other keys of the file do not.
#[test]
fn only_mcp_servers_change_the_claude_mark() {
    let file = std::env::temp_dir().join(format!("codehead-claude-json-{}", std::process::id()));

    let hash = |text: &str| {
        std::fs::write(&file, text).unwrap();
        claude_servers(&file)
    };

    let base = hash(r#"{"numStartups":1,"projects":{"/r":{"mcpServers":{}}}}"#);
    let counted = hash(r#"{"numStartups":2,"projects":{"/r":{"mcpServers":{}}}}"#);
    let added = hash(r#"{"numStartups":2,"projects":{"/r":{"mcpServers":{"x":{"command":"sh"}}}}}"#);

    assert!(base.is_some());
    assert_eq!(base, counted);
    assert_ne!(base, added);
    assert_eq!(
        base,
        hash(r#"{"projects":{"/r":{},"/wt":{"mcpServers":{},"hasTrustDialogAccepted":false}}}"#)
    );
    assert_ne!(
        base,
        hash(r#"{"numStartups":1,"projects":{"/r":{"mcpServers":{},"enableAllProjectMcpServers":true}}}"#)
    );

    let _ = std::fs::remove_file(&file);
}
