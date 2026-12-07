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

/// What runs later → its mark (latest change time, or a hash of its content).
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

/// What NOW has new or changed since BEFORE.
pub(crate) fn changed(before: &Marks, now: &Marks) -> Vec<String> {
    now.iter()
        .filter(|(name, mark)| before.get(*name) != Some(mark))
        .map(|(name, _)| name.clone())
        .collect()
}

/// The latest change (ns) of PATH and of what lies DEPTH levels below it. None: 0 PATH.
fn stamp(path: &Path, depth: usize) -> Option<u64> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    let own = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_nanos() as u64);

    if !meta.is_dir() || depth == 0 {
        return Some(own);
    }

    let below = entries(path).filter_map(|entry| stamp(&entry, depth - 1)).max();

    Some(own.max(below.unwrap_or(0)))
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

    let installs: Vec<(u64, PathBuf)> = dirs_below(&dir.join("cache"), 3)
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

/// The latest change (ns) in the plugin at INSTALL: not of INSTALL itself and not of `.in_use`,
/// where each Claude Code session leaves its mark.
fn install_mark(install: &Path) -> u64 {
    entries(install)
        .filter(|entry| !entry.ends_with(".in_use"))
        .filter_map(|entry| stamp(&entry, 2))
        .max()
        .unwrap_or(0)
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
