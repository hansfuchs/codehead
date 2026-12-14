use std::path::{Path, PathBuf};

use super::{copy_settings, move_transcripts, prepare};
use crate::domain::spaces::Space;
use crate::infra::claude::project_name;
use crate::infra::fixture::temp_dir;

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn copy_settings_keeps_the_allowlist_only() {
    let dir = temp_dir("space-settings");
    let own = dir.join("own.json");
    let target = dir.join("settings.json");

    write(
        &own,
        r#"{"model":"opus","permissions":{"allow":["Bash"]},"env":{"FAKE":"x"},"mcpServers":{"fake":{}},
        "apiKeyHelper":"fake","awsAuthRefresh":"fake","awsCredentialExport":"fake","otelHeadersHelper":"fake",
        "hooks":{},"statusLine":{},"enabledPlugins":{}}"#,
    );
    copy_settings(&own, &target).unwrap();

    let copied: serde_json::Value = serde_json::from_str(&read(&target)).unwrap();
    let mut keys: Vec<&String> = copied.as_object().unwrap().keys().collect();

    keys.sort();

    assert_eq!(keys, ["model", "permissions"]);
}

#[test]
fn copy_settings_takes_an_owner_edit_at_the_next_copy() {
    let dir = temp_dir("space-settings-edit");
    let own = dir.join("own.json");
    let target = dir.join("settings.json");

    copy_settings(&own, &target).unwrap();

    assert_eq!(read(&target), "{}");

    write(&own, r#"{"model":"sonnet","env":{"FAKE":"x"}}"#);
    copy_settings(&own, &target).unwrap();

    assert_eq!(read(&target).replace(char::is_whitespace, ""), r#"{"model":"sonnet"}"#);
}

#[test]
fn prepare_links_prompt_files_and_marks_onboarding_once() {
    let base = temp_dir("space-prepare");
    let own = base.join("own");
    let dir = base.join("space");

    write(&own.join("CLAUDE.md"), "rules");
    write(&own.join("settings.json"), r#"{"env":{"FAKE":"x"}}"#);
    prepare(&dir, &own).unwrap();
    write(&dir.join(".claude.json"), "{\"kept\":true}");
    prepare(&dir, &own).unwrap();

    assert_eq!(read(&dir.join("CLAUDE.md")), "rules");
    assert_eq!(read(&dir.join("settings.json")), "{}");
    assert_eq!(read(&dir.join(".claude.json")), "{\"kept\":true}");
}

/// A space `work` with 1 root, beside a 0-space folder: (base, from, into, work root, other).
fn transcripts(tag: &str) -> (PathBuf, PathBuf, PathBuf, PathBuf, PathBuf) {
    let base = std::fs::canonicalize(temp_dir(tag)).unwrap();
    let root = base.join("w").join("work");
    let other = base.join("w").join("misc");

    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&other).unwrap();

    (
        base.clone(),
        base.join("projects"),
        base.join("space").join("projects"),
        root,
        other,
    )
}

fn work(root: &Path) -> Space {
    Space {
        id: "work".into(),
        roots: vec![root.to_string_lossy().into_owned()],
        ..Space::default()
    }
}

#[test]
fn move_transcripts_moves_the_space_folders_and_leaves_the_others() {
    let (_, from, into, root, other) = transcripts("space-moves");
    let space = work(&root);
    let repo = project_name(&root.join("repo"));

    write(&from.join(project_name(&root)).join("a.jsonl"), "root");
    write(&from.join(&repo).join("memory").join("m.md"), "memory");
    write(&from.join(project_name(&other)).join("b.jsonl"), "other");
    move_transcripts(&from, &into, &space, std::slice::from_ref(&space));
    move_transcripts(&from, &into, &space, std::slice::from_ref(&space));

    assert_eq!(read(&into.join(project_name(&root)).join("a.jsonl")), "root");
    assert_eq!(read(&into.join(&repo).join("memory").join("m.md")), "memory");
    assert!(!from.join(&repo).exists());
    assert_eq!(read(&from.join(project_name(&other)).join("b.jsonl")), "other");
    assert!(!into.join(project_name(&other)).exists());
}

#[test]
fn move_transcripts_never_overwrites_a_file_of_the_space() {
    let (_, from, into, root, _) = transcripts("space-moves-merge");
    let space = work(&root);
    let name = project_name(&root);

    write(&from.join(&name).join("a.jsonl"), "old");
    write(&from.join(&name).join("b.jsonl"), "new");
    write(&into.join(&name).join("a.jsonl"), "space");
    move_transcripts(&from, &into, &space, std::slice::from_ref(&space));

    assert_eq!(read(&into.join(&name).join("a.jsonl")), "space");
    assert_eq!(read(&into.join(&name).join("b.jsonl")), "new");
    assert_eq!(read(&from.join(&name).join("a.jsonl")), "old");
    assert!(!from.join(&name).join("b.jsonl").exists());
}

#[test]
fn move_transcripts_leaves_a_folder_of_another_space_inside_the_root() {
    let (_, from, into, root, _) = transcripts("space-moves-nested");
    let space = work(&root);
    let inner = Space {
        id: "personal".into(),
        roots: vec![root.join("mine").to_string_lossy().into_owned()],
        ..Space::default()
    };
    let name = project_name(&root.join("mine"));

    write(&from.join(&name).join("a.jsonl"), "mine");
    move_transcripts(&from, &into, &space, &[space.clone(), inner]);

    assert_eq!(read(&from.join(&name).join("a.jsonl")), "mine");
    assert!(!into.join(&name).exists());
}

fn spaces_with_mcp() -> [Space; 2] {
    [
        Space {
            id: "work".into(),
            mcp: vec!["jira".into()],
            ..Space::default()
        },
        Space {
            id: "personal".into(),
            mcp: vec!["notion".into()],
            ..Space::default()
        },
    ]
}

const CODEX_CONFIG: &str = "model = \"gpt-5.5\" # the owner's pick\n\n[mcp_servers.jira]\ncommand = \"jira-mcp\"\n\n[mcp_servers.notion]\ncommand = \"notion-mcp\"\n\n[mcp_servers.files]\ncommand = \"files-mcp\"\n";

#[test]
fn codex_config_drops_the_mcp_servers_of_other_spaces() {
    let config = super::codex_config(CODEX_CONFIG, &spaces_with_mcp(), "work").unwrap();

    assert!(
        config.contains("[mcp_servers.jira]") && config.contains("[mcp_servers.files]"),
        "{config}"
    );
    assert!(!config.contains("notion"), "{config}");
    assert!(config.contains("model = \"gpt-5.5\" # the owner's pick"), "{config}");
}

#[test]
fn codex_config_without_mcp_servers_stays_as_is() {
    let config = super::codex_config("model = \"o3\"\n", &spaces_with_mcp(), "work").unwrap();

    assert_eq!(config, "model = \"o3\"\n");
}

#[test]
fn write_codex_config_replaces_the_link_and_leaves_the_owner_file() {
    let dir = temp_dir("space-codex-config");
    let own = dir.join("own");
    let home = dir.join("home");

    write(&own.join("config.toml"), CODEX_CONFIG);
    std::fs::create_dir_all(&home).unwrap();
    std::os::unix::fs::symlink(own.join("config.toml"), home.join("config.toml")).unwrap();
    super::write_codex_config(&home, &own, &spaces_with_mcp(), "personal");

    let written = read(&home.join("config.toml"));

    assert!(
        std::fs::read_link(home.join("config.toml")).is_err(),
        "a file of its own, 0 link"
    );
    assert!(written.contains("notion") && !written.contains("jira"), "{written}");
    assert_eq!(
        read(&own.join("config.toml")),
        CODEX_CONFIG,
        "the owner's file untouched"
    );
}
