//! A space's own Claude Code state dir (`CLAUDE_CONFIG_DIR`): transcripts, memory, history,
//! `.claude.json`, todos and MCP servers of that space only. Codex needs 0 dir of its own: a codex
//! subscription's account dir is its `CODEX_HOME` (its login lives there), and a subscription is
//! in 1 space; only its `config.toml` is its own (`write_codex_config`: 0 other space's MCP).

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::domain::spaces::Space;

/// What a space's claude dir links from `~/.claude`: the owner's prompt files only.
const CLAUDE_SHARED: [&str; 2] = ["skills", "CLAUDE.md"];

/// The keys of the owner's `settings.json` a space's claude dir gets. Never `env`, `apiKeyHelper`,
/// `awsAuthRefresh`, `awsCredentialExport`, `otelHeadersHelper` (tokens), `mcpServers`,
/// `enabledPlugins` (per space), `hooks`, `statusLine` (programs: a work hook must not run on a
/// personal thread).
const SETTINGS_KEYS: [&str; 6] = [
    "permissions",
    "model",
    "effortLevel",
    "outputStyle",
    "alwaysThinkingEnabled",
    "includeCoAuthoredBy",
];

/// The claude state dir of HARNESS on a thread in SPACE: `<data>/spaces/<id>/claude`. None: 0
/// space, another harness, or SPACE holds the default login (its dir: `~/.claude`).
pub(crate) fn claude_dir(space: Option<&Space>, harness: &str) -> Option<PathBuf> {
    let space = space?;
    let own = super::harness_of_key(harness) == "claude" && !space.subscriptions.iter().any(|key| key == "claude");

    own.then(|| crate::engine::data_dir().join("spaces").join(&space.id).join("claude"))
}

/// Claude Code's transcripts of a thread in SPACE: its state dir's, else `~/.claude/projects`.
pub(crate) fn claude_projects(space: Option<&Space>) -> PathBuf {
    claude_dir(space, "claude").map_or_else(crate::infra::claude::projects_root, |dir| dir.join("projects"))
}

/// Every claude `projects` dir there is: the default one, each space's.
pub(crate) fn all_claude_projects() -> Vec<PathBuf> {
    let spaces = std::fs::read_dir(crate::engine::data_dir().join("spaces"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path().join("claude").join("projects"));

    std::iter::once(crate::infra::claude::projects_root())
        .chain(spaces)
        .filter(|dir| dir.is_dir())
        .collect()
}

/// DIR ready for a claude start: `skills` + `CLAUDE.md` linked from `~/.claude`, `settings.json`
/// copied (`copy_settings`) at each start: an owner edit arrives at the next one.
pub(crate) fn prepare_claude_dir(dir: &Path) -> Result<(), String> {
    prepare(dir, &crate::infra::config::home().join(".claude"))
}

/// `prepare_claude_dir` of DIR from the owner's claude dir OWN.
fn prepare(dir: &Path, own: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    super::link_shared(dir, own, &CLAUDE_SHARED);
    copy_settings(&own.join("settings.json"), &dir.join("settings.json"))?;

    // shortcut: a fresh dir gets the onboarding mark only; unverified that a token start (`-p`,
    // stream-json) needs more of `.claude.json`. Add what the 1st real start asks for.
    let state = dir.join(".claude.json");
    if std::fs::symlink_metadata(&state).is_ok() {
        return Ok(());
    }

    crate::engine::write_atomic(&state, b"{\"hasCompletedOnboarding\":true}\n")
        .map_err(|error| format!("{}: {error}", state.display()))
}

/// The owner's settings file OWN as TARGET, with the `SETTINGS_KEYS` only. 0 file: `{}`.
fn copy_settings(own: &Path, target: &Path) -> Result<(), String> {
    let owner: Value = std::fs::read(own)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let kept: serde_json::Map<String, Value> = SETTINGS_KEYS
        .iter()
        .filter_map(|key| Some(((*key).to_string(), owner.get(key)?.clone())))
        .collect();
    let bytes = serde_json::to_vec_pretty(&Value::Object(kept)).map_err(|error| error.to_string())?;

    crate::engine::write_atomic(target, &bytes).map_err(|error| format!("{}: {error}", target.display()))
}

/// At host start of THREAD: its space's claude dir takes over the transcripts and memory of the
/// space's folders from `~/.claude/projects`.
pub(crate) fn move_transcripts_of(thread: &crate::engine::store::Thread) {
    let Ok(Some(space)) = crate::domain::spaces::find(thread.space.as_deref()) else {
        return;
    };
    let Some(dir) = claude_dir(Some(&space), "claude") else {
        return;
    };

    move_transcripts(
        &crate::infra::claude::projects_root(),
        &dir.join("projects"),
        &space,
        &crate::domain::spaces::all(),
    );
}

/// The project dirs of FROM (Claude Code's `projects`) whose folder lies in SPACE (its longest
/// root among SPACES') into INTO: a rename, a dir there already merged. 0 file overwritten,
/// 0-space folders stay.
fn move_transcripts(from: &Path, into: &Path, space: &Space, spaces: &[Space]) {
    let roots: Vec<(&str, String, PathBuf)> = spaces
        .iter()
        .flat_map(|space| {
            space.roots.iter().map(move |root| {
                let path = crate::infra::config::expand(root);
                let real = std::fs::canonicalize(&path).unwrap_or(path);

                (space.id.as_str(), crate::infra::claude::project_name(&real), real)
            })
        })
        .collect();

    for entry in std::fs::read_dir(from).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let owner = roots
            .iter()
            .filter(|(_, encoded, _)| under(&name, encoded))
            .max_by_key(|(_, encoded, _)| encoded.len());

        if let Some((id, _, root)) = owner
            && *id == space.id
            && !ambiguous(&name, root)
            && std::fs::create_dir_all(into).is_ok()
        {
            merge(&entry.path(), &into.join(&name));
        }
    }
}

/// Project dir NAME is the one of folder ENCODED or of a folder in it.
fn under(name: &str, encoded: &str) -> bool {
    name.strip_prefix(encoded)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
}

/// A folder beside ROOT encodes to a start of NAME too (`/p/work-old` beside `/p/work`: Claude's
/// encoding writes `/` and `-` both as `-`): NAME stays. shortcut: a gone sibling or an ancestor
/// clash (`/p-work` and `/p/work`) is not seen; check deeper when 1 turns up.
fn ambiguous(name: &str, root: &Path) -> bool {
    let (Some(parent), Some(own)) = (root.parent(), root.file_name()) else {
        return false;
    };

    std::fs::read_dir(parent)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name() != own)
        .any(|entry| under(name, &crate::infra::claude::project_name(&entry.path())))
}

/// SOURCE into TARGET: a rename when TARGET is absent, else entry by entry (both real dirs); an
/// entry TARGET holds already stays in SOURCE. SOURCE goes once empty.
fn merge(source: &Path, target: &Path) {
    let real_dir = |path: &Path| std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir());

    if std::fs::symlink_metadata(target).is_err() {
        let _ = std::fs::rename(source, target);

        return;
    }

    if !real_dir(source) || !real_dir(target) {
        return;
    }

    for entry in std::fs::read_dir(source).into_iter().flatten().flatten() {
        merge(&entry.path(), &target.join(entry.file_name()));
    }

    let _ = std::fs::remove_dir(source);
}

/// The owner's codex `config.toml` (TEXT) for an account of SPACE: 0 `mcp_servers` entry another
/// space lists in `mcp` (wall 6). Err: TEXT is 0 TOML.
pub(crate) fn codex_config(text: &str, spaces: &[Space], space: &str) -> Result<String, String> {
    let mut document = text
        .parse::<toml_edit::DocumentMut>()
        .map_err(|error| format!("codex config.toml: {error}"))?;
    let Some(servers) = document
        .get_mut("mcp_servers")
        .and_then(toml_edit::Item::as_table_like_mut)
    else {
        return Ok(document.to_string());
    };

    let names: Vec<String> = servers.iter().map(|(name, _)| name.to_string()).collect();

    for name in names {
        if !crate::domain::spaces::tool_reaches(spaces, &name, Some(space)) {
            servers.remove(&name);
        }
    }

    Ok(document.to_string())
}

/// `config.toml` of the codex account home HOME, an account of SPACE: OWN's (`codex_config`), a
/// file of its own written at each start in place of the link the other accounts get. OWN has
/// 0 config, or 1 that is 0 TOML: 0 config in HOME either (codex's defaults).
pub(crate) fn write_codex_config(home: &Path, own: &Path, spaces: &[Space], space: &str) {
    let target = home.join("config.toml");
    let text = std::fs::read_to_string(own.join("config.toml")).ok();

    let Some(config) = text.and_then(|text| codex_config(&text, spaces, space).ok()) else {
        let _ = std::fs::remove_file(&target);

        return;
    };

    let temp = home.join(format!("config.toml.{}", std::process::id()));

    // a rename replaces a link in TARGET's place, never writes through it into OWN's file
    if std::fs::write(&temp, config).is_err() || std::fs::rename(&temp, &target).is_err() {
        let _ = std::fs::remove_file(&temp);
    }
}

#[cfg(test)]
#[path = "accounts_space_state_tests.rs"]
mod tests;
