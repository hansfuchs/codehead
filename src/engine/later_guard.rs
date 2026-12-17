//! What runs as the owner later, outside the sandbox: `sandbox::runs_later` in the
//! thread's checkouts and their main checkouts, the harnesses' programs in their state dirs,
//! the MCP servers of `~/.claude.json`. The checkouts' ones are the owner's setup (editor,
//! harness, direnv files): the agent writes them. The harnesses' programs stay read only; a
//! missing one the sandbox cannot guard (0 path to bind), and Claude Code writes
//! `~/.claude.json` itself. The host notes them when a turn starts; at its end each one that
//! came or changed is named: the owner reads it before the next `claude` there.
//! Claude Code's plugins dir gets a mark of its own (`plugins_mark`): Claude Code writes its
//! bookkeeping there at each session start.

use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use super::sandbox::{AUTOSTART, HARNESS_PROGRAMS, PROGRAMS, runs_later};

/// What runs later → its mark (a hash of its files or of its content).
pub(crate) type Marks = BTreeMap<String, u64>;

const CLAUDE_SERVERS: &str = "~/.claude.json MCP servers or trust";

const CLAUDE_PLUGINS: &str = ".claude/plugins";

/// Keys of `~/.claude.json` (the user's and each project's) that start programs: MCP servers,
/// and the trust that runs a checkout's `.mcp.json` without asking.
const CLAUDE_KEYS: [&str; 4] = [
    "mcpServers",
    "enabledMcpjsonServers",
    "enableAllProjectMcpServers",
    "hasTrustDialogAccepted",
];

/// The marks of `runs_later` in DIRS, of the harnesses' programs in their state dirs (a
/// symlinked `~/.claude/settings.json` gets 0 read-only bind of its own: a new file can take
/// its place) and of the MCP servers in `~/.claude.json` now.
pub(crate) fn snapshot(dirs: &[PathBuf]) -> Marks {
    let home = crate::infra::config::home();
    let harness_programs = HARNESS_PROGRAMS
        .iter()
        .filter(|name| !name.ends_with("versions") && **name != CLAUDE_PLUGINS)
        .map(|name| (home.join(name), 1));
    let mut marks: Marks = dirs
        .iter()
        .flat_map(|dir| runs_later(dir, &home).into_iter().map(|path| (path, 3)))
        .chain(harness_programs)
        .filter_map(|(path, depth)| Some((path.display().to_string(), stamp(&path, depth)?)))
        .collect();

    // `open` writes $HOME: a startup file or a dir on PATH that was not there gets 0 read-only
    // bind (`~/bin/git`, `~/.zshenv`); 1 that came is named (an update of 1 there is not)
    marks.extend(
        AUTOSTART
            .iter()
            .chain(PROGRAMS.iter())
            .map(|name| home.join(name))
            .filter(|path| path.symlink_metadata().is_ok())
            .map(|path| (path.display().to_string(), 0)),
    );

    if let Some(servers) = claude_servers(&home.join(".claude.json")) {
        marks.insert(CLAUDE_SERVERS.into(), servers);
    }

    let plugins = home.join(CLAUDE_PLUGINS);

    if let Some(mark) = plugins_mark(&plugins) {
        marks.insert(plugins.display().to_string(), mark);
    }

    marks
}

/// What NOW has new or changed since BEFORE, and each dir that lost its last file.
pub(crate) fn changed(before: &Marks, now: &Marks) -> Vec<String> {
    let emptied = before
        .keys()
        .filter(|name| !now.contains_key(*name) && Path::new(name).is_dir());

    now.iter()
        .filter(|(name, mark)| before.get(*name) != Some(mark))
        .map(|(name, _)| name)
        .chain(emptied)
        .cloned()
        .collect()
}

/// A hash of the files at PATH down to DEPTH levels below it: path, size, change time. None: 0
/// file with content. Claude Code's sandbox puts empty mount points into `.claude` for each
/// command and takes them away again: empty files, empty dirs and a dir's own time change 0.
fn stamp(path: &Path, depth: usize) -> Option<u64> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if meta.is_dir() && depth > 0 {
        return stamp_all(entries(path), depth - 1);
    }

    let empty = if meta.is_dir() {
        entries(path).next().is_none()
    } else {
        meta.len() == 0
    };
    if empty {
        return None;
    }

    let mut hasher = std::hash::DefaultHasher::new();

    (meta.len(), meta.modified().ok()).hash(&mut hasher);

    Some(hasher.finish())
}

/// The `stamp`s of PATHS as 1. None: 0 file with content in them.
fn stamp_all(paths: impl Iterator<Item = PathBuf>, depth: usize) -> Option<u64> {
    let mut stamps: Vec<(u64, PathBuf)> = paths.filter_map(|path| Some((stamp(&path, depth)?, path))).collect();
    if stamps.is_empty() {
        return None;
    }

    let mut hasher = std::hash::DefaultHasher::new();

    stamps.sort();
    stamps.hash(&mut hasher);

    Some(hasher.finish())
}

fn entries(dir: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
}

/// A hash of what starts programs in Claude Code's plugins DIR: the installed plugins, the
/// marketplaces, the content of each installed plugin. Claude Code's own bookkeeping there
/// (`store`, `.in_use`, its caches, the marketplaces' refresh time), written at each session
/// start, changes 0. None: 0 DIR.
fn plugins_mark(dir: &Path) -> Option<u64> {
    dir.symlink_metadata().ok()?;

    let installs: Vec<(Option<u64>, PathBuf)> = dirs_below(&dir.join("cache"), 3)
        .into_iter()
        .chain(dirs_below(&dir.join("synced"), 2))
        .map(|install| (install_mark(&install), install))
        .collect();
    let mut hasher = std::hash::DefaultHasher::new();

    std::fs::read(dir.join("installed_plugins.json")).ok().hash(&mut hasher);
    marketplaces(&dir.join("known_marketplaces.json")).hash(&mut hasher);
    installs.hash(&mut hasher);

    Some(hasher.finish())
}

/// The dirs DEPTH levels below DIR, in the order of their names.
fn dirs_below(dir: &Path, depth: usize) -> Vec<PathBuf> {
    if depth == 0 {
        return vec![dir.to_path_buf()];
    }

    let mut dirs: Vec<PathBuf> = entries(dir)
        .filter(|entry| entry.is_dir())
        .flat_map(|entry| dirs_below(&entry, depth - 1))
        .collect();

    dirs.sort();
    dirs
}

/// The files of the plugin at INSTALL as 1 mark: not of INSTALL itself and not of `.in_use`,
/// where each Claude Code session leaves its mark.
fn install_mark(install: &Path) -> Option<u64> {
    stamp_all(entries(install).filter(|entry| !entry.ends_with(".in_use")), 2)
}

/// The marketplaces of FILE without the time of their last refresh.
fn marketplaces(file: &Path) -> Option<String> {
    let mut known: serde_json::Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    let sources = known
        .as_object_mut()?
        .values_mut()
        .filter_map(serde_json::Value::as_object_mut);

    for source in sources {
        source.remove("lastUpdated");
    }

    Some(known.to_string())
}

/// A hash of `CLAUDE_KEYS` in the Claude config FILE that are set: a new project's entry with
/// the defaults (each harness turn in a new worktree makes one) changes 0.
fn claude_servers(file: &Path) -> Option<u64> {
    use serde_json::Value;

    let config: Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    let projects = config["projects"].as_object().into_iter().flatten();

    let set = |value: &Value| {
        !matches!(value, Value::Null | Value::Bool(false))
            && value != &serde_json::json!({})
            && value != &serde_json::json!([])
    };

    let servers: Vec<String> = std::iter::once(("", &config))
        .chain(projects.map(|(name, project)| (name.as_str(), project)))
        .flat_map(|(name, scope)| CLAUDE_KEYS.map(|key| (name, key, &scope[key])))
        .filter(|(_, _, value)| set(value))
        .map(|(name, key, value)| format!("{name} {key}: {value}"))
        .collect();
    let mut hasher = std::hash::DefaultHasher::new();

    servers.hash(&mut hasher);

    Some(hasher.finish())
}

#[cfg(test)]
#[path = "later_guard_tests.rs"]
mod tests;
