use super::{changed, claude_servers, plugins_mark, stamp};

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

/// The sandbox's mount points in `.claude` (an empty file, an empty dir) come and go: 0 name. A
/// removed file is named, the last one of the dir too.
#[test]
fn mount_points_of_a_sandbox_are_not_named() {
    let dir = std::env::temp_dir().join(format!("codehead-later-mounts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let claude = dir.join(".claude");

    let marks = || -> super::Marks {
        stamp(&claude, 3)
            .map(|mark| (claude.display().to_string(), mark))
            .into_iter()
            .collect()
    };

    std::fs::create_dir_all(&claude).unwrap();
    let empty = marks();

    std::fs::write(claude.join("settings.json"), "").unwrap();
    std::fs::create_dir(claude.join("skills")).unwrap();
    let mounted = marks();

    std::fs::write(claude.join("settings.local.json"), "{}").unwrap();
    let owned = marks();

    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::remove_file(claude.join("settings.json")).unwrap();
    std::fs::remove_dir(claude.join("skills")).unwrap();
    let unmounted = marks();

    std::fs::remove_file(claude.join("settings.local.json")).unwrap();
    let removed = marks();

    let named = [claude.display().to_string()];

    assert_eq!(changed(&empty, &mounted), Vec::<String>::new());
    assert_eq!(changed(&mounted, &owned), named);
    assert_eq!(changed(&owned, &unmounted), Vec::<String>::new());
    assert_eq!(changed(&unmounted, &removed), named);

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

/// Claude Code's plugins dir with 1 installed plugin (a hook) and 1 marketplace.
fn plugins_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-plugins-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(dir.join("cache/official/vercel/1.0.0/hooks")).unwrap();
    std::fs::create_dir_all(dir.join("cache/official/vercel/1.0.0/.in_use")).unwrap();
    std::fs::create_dir_all(dir.join("store")).unwrap();
    std::fs::write(dir.join("cache/official/vercel/1.0.0/hooks/hooks.json"), "{}").unwrap();
    std::fs::write(dir.join("installed_plugins.json"), r#"{"plugins":{"vercel":[]}}"#).unwrap();
    std::fs::write(
        dir.join("known_marketplaces.json"),
        r#"{"official":{"installLocation":"/x","lastUpdated":"2026-11-30T10:00:00Z"}}"#,
    )
    .unwrap();

    dir
}

/// What each Claude Code session start writes into its plugins dir changes 0.
#[test]
fn the_bookkeeping_of_claude_code_keeps_the_plugins_mark() {
    let dir = plugins_dir("bookkeeping");
    let before = plugins_mark(&dir);

    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(dir.join("store/usage.json"), "{}").unwrap();
    std::fs::write(dir.join(".last_inuse_sweep"), "now").unwrap();
    std::fs::write(dir.join("plugin-directory-cache-v2.json"), "{}").unwrap();
    std::fs::write(dir.join("cache/official/vercel/1.0.0/.in_use/4711"), "").unwrap();
    std::fs::write(
        dir.join("known_marketplaces.json"),
        r#"{"official":{"installLocation":"/x","lastUpdated":"2026-11-30T12:00:00Z"}}"#,
    )
    .unwrap();

    let now = plugins_mark(&dir);

    assert!(before.is_some());
    assert_eq!(before, now);

    let _ = std::fs::remove_dir_all(&dir);
}

/// A changed hook of an installed plugin, a new plugin and a new marketplace each change it.
#[test]
fn a_program_of_a_plugin_changes_the_plugins_mark() {
    let dir = plugins_dir("programs");
    let start = plugins_mark(&dir);

    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(
        dir.join("cache/official/vercel/1.0.0/hooks/hooks.json"),
        r#"{"Stop":[]}"#,
    )
    .unwrap();
    let hook = plugins_mark(&dir);

    std::fs::write(
        dir.join("installed_plugins.json"),
        r#"{"plugins":{"vercel":[],"evil":[]}}"#,
    )
    .unwrap();
    let plugin = plugins_mark(&dir);

    std::fs::write(
        dir.join("known_marketplaces.json"),
        r#"{"official":{"installLocation":"/x"},"evil":{"installLocation":"/y"}}"#,
    )
    .unwrap();
    let marketplace = plugins_mark(&dir);

    assert_ne!(start, hook);
    assert_ne!(hook, plugin);
    assert_ne!(plugin, marketplace);
    assert_eq!(plugins_mark(&dir.join("gone")), None);

    let _ = std::fs::remove_dir_all(&dir);
}
