//! Settings. Per key: env var first, then the files (device, shared, codehead.toml), then the built-in default.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::RwLock;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct File {
    pub notes: Option<String>,
    /// Home repo: a git repo with AGENTS.md (steering, notes, other repos) every agent reads.
    pub home: Option<String>,
    /// This device's name: its file in the home repo (`codehead/devices/<device>.toml`). Unset: the host name.
    pub device: Option<String>,
    /// Repo of the new tab's where row; unset: the repo of the dir codehead starts in.
    pub repo: Option<String>,
    pub styles: Option<String>,
    pub prefix: Option<String>,
    pub models: Option<String>,
    /// Thread view messages: `bubbles` (default) or `lines`.
    pub messages: Option<String>,
    /// Thread view thoughts: `hidden` (default), `folded` or `open`.
    pub thoughts: Option<String>,
    /// What an agent learns of edits in its worktree that are not its own: `off`, `files` or `diff` (default).
    pub edits: Option<String>,
    /// How hard the system prompt pushes for the smallest change: `off`, `lite`, `full` (default) or `ultra`.
    pub lean_code: Option<String>,
    /// Blank lines between the steps of an agent's code: `off`, `note` (tells the agent) or `fix` (default).
    pub density: Option<String>,
    /// An agent's long comments: `off` or `note` (default: tells the agent at its next turn).
    pub comments: Option<String>,
    /// Old name of `classify`: `claude:<model>` or `off`.
    pub rank: Option<String>,
    /// Side jobs (`engine::side_jobs::Spec`). Unset: the 1st installed harness, its cheapest model.
    pub classify: Option<String>,
    pub review: Option<String>,
    pub commit: Option<String>,
    pub handoff: Option<String>,
    pub workers: Option<String>,
    /// OpenAI-compatible servers besides the presets (`engine::endpoints`): `name=url, …`.
    pub endpoints: Option<String>,
    /// The IDE: `auto` (default), a command name (code, cursor, zed, idea …) or a path.
    pub editor: Option<String>,
    /// The editor of the code tab: `auto` (default: hx, then nvim), `off`, `hx`, `nvim` or a command line.
    pub code_editor: Option<String>,
    /// The code tab's terminals: `right` of the editor (default) or `bottom`.
    pub terminals: Option<String>,
    /// Columns they are wider than the smallest column.
    pub terminals_width: Option<String>,
    /// Rows they are higher (below 0: lower) than a third of the tab.
    pub terminals_height: Option<String>,
    /// Dev server ports: `auto` (default: portless when on PATH), `portless`, `block`.
    pub ports: Option<String>,
    /// Files view image + pdf previews: `auto` (default: from the terminal's env), `kitty`, `iterm2`, `sixel` or `off`.
    pub previews: Option<String>,
    /// Animations: `on` (default) or `off` (`domain::motion`).
    pub motion: Option<String>,
    /// The agents' sandbox: `os` (default), `container`, `ssh:<host>`, `provider:<name>` or `off`.
    pub sandbox: Option<String>,
    /// The image of `sandbox = "container"` when the repo has 0 `.devcontainer/`.
    pub container_image: Option<String>,
    /// Sandboxed network: `on` (default) or `allow` (only the hosts of `network_allow`).
    pub network: Option<String>,
    /// Hosts of `network = "allow"`, space or comma separated; `localhost:4000`: that port only.
    pub network_allow: Option<String>,
    /// Agents outside their checkouts: `open` (default: read + write), `read` or `private` (other repos hidden).
    pub sandbox_access: Option<String>,
    /// More paths sandboxed agents write in, space separated.
    pub sandbox_write: Option<String>,
    /// More paths sandboxed agents only read, space separated.
    pub sandbox_read: Option<String>,
    /// More paths 0 sandboxed agent reads, space separated.
    pub sandbox_deny: Option<String>,
    /// Paths a worktree's setup script reads in its sandbox, space separated; relative: to the main checkout.
    pub setup_read: Option<String>,
    /// `[keys] sidebar`: the threads (alt+t): the popup over every screen.
    pub sidebar_key: Option<String>,
    /// `[keys] quick`: the quick modal (alt+m, on every screen).
    pub quick_key: Option<String>,
    /// `[keys] command`: the char that opens the command dropdown (`>`).
    pub command_key: Option<String>,
    /// `[keys] notifications`: the notifications list (ctrl+n, outside the code tab's editor).
    pub notifications_key: Option<String>,
    /// `[keys] terminal`: from the code tab's editor to its terminal and back (ctrl+t).
    pub terminal_key: Option<String>,
    /// `[colors] scheme`: a preset (`palette::PRESETS`).
    pub scheme: Option<String>,
    /// `[colors]` overrides: color name (`theme::NAMES`, or an old name of `theme::ALIASES`) → `#RRGGBB`.
    pub colors: BTreeMap<String, String>,
    pub aliases: BTreeMap<String, String>,
    /// `[harness.<name>]`: defaults of a harness's agents (`HARNESS_FIELDS`) → value.
    pub harness: BTreeMap<String, BTreeMap<String, String>>,
    /// `[prices."<model>"]`: $ per 1M tokens of a model. Saves leave the table's text as it is.
    pub prices: BTreeMap<String, Price>,
}

/// Fields of a `[harness.<name>]` table.
pub(crate) const HARNESS_FIELDS: [&str; 7] = ["model", "effort", "command", "args", "side", "subagent", "login_env"];

/// The model of side jobs on HARNESS. None: the harness's default (codehead knows no cheapest model of it).
pub(crate) fn side_model(harness: &str) -> Option<String> {
    let name = harness.split('/').next().unwrap_or_default();

    harness_opt(name, "side")
        .filter(|model| !model.trim().is_empty())
        .or_else(|| (name == "claude").then(|| "haiku".to_string()))
}

/// Field FIELD of `[harness.NAME]`, read from the file now (a long-lived host sees edits).
pub(crate) fn harness_opt(name: &str, field: &str) -> Option<String> {
    let file = read_layers(&path()).map_or_default(|layers| layers.merged());

    file.harness
        .get(name)?
        .get(field)
        .cloned()
        .filter(|value| !value.trim().is_empty())
}

static CFG: OnceLock<RwLock<File>> = OnceLock::new();

pub(crate) fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
}

#[cfg(not(test))]
pub(crate) fn config_home() -> PathBuf {
    home().join(".config")
}

/// Tests never read or write the owner's agents.
#[cfg(test)]
pub(crate) fn config_home() -> PathBuf {
    crate::engine::data_dir().join("config")
}

/// Snapshots, seen marks. A data dir in temp (tests) has its cache beside it, never the owner's.
pub(crate) fn cache_dir() -> PathBuf {
    let data = crate::engine::data_dir();

    // temp dir: only a check, 0 write (a data dir there: a test's)
    if data.starts_with(std::env::temp_dir()) {
        return data.join("cache");
    }

    home().join(".cache/codehead")
}

pub(crate) fn path() -> PathBuf {
    std::env::var_os("CODEHEAD_CONFIG")
        .filter(|value| !value.is_empty())
        .map_or_else(|| home().join(".config/codehead.toml"), PathBuf::from)
}

/// `~` and `~/x` → $HOME; relative paths resolve against $HOME.
pub(crate) fn expand(path: &str) -> PathBuf {
    let rest = path.strip_prefix("~/").or(if path == "~" { Some("") } else { None });

    match rest {
        Some(rest) => home().join(rest),
        None => home().join(path),
    }
}

/// Missing file → defaults. Broken file → error (codehead refuses to start on a typo).
pub(crate) fn load() -> Result<File, String> {
    if let Some(lock) = CFG.get() {
        return lock.read().map(|file| file.clone()).map_err(|error| error.to_string());
    }

    let file = read_layers(&path())?.merged();

    values::look_of(&file);
    CFG.get_or_init(|| RwLock::new(file))
        .read()
        .map(|file| file.clone())
        .map_err(|error| error.to_string())
}

fn get() -> File {
    load().unwrap_or_else(|error| crate::infra::terminal::fail(&error, 2))
}

/// The plain keys of a settings file (the tables: colors, aliases, harness).
const PLAIN_KEYS: [&str; 43] = [
    "notes",
    "home",
    "device",
    "repo",
    "styles",
    "prefix",
    "models",
    "messages",
    "thoughts",
    "edits",
    "lean_code",
    "density",
    "comments",
    "rank",
    "classify",
    "review",
    "commit",
    "handoff",
    "workers",
    "endpoints",
    "editor",
    "code_editor",
    "terminals",
    "terminals_width",
    "terminals_height",
    "ports",
    "previews",
    "motion",
    "sandbox",
    "network",
    "network_allow",
    "sandbox_access",
    "sandbox_write",
    "sandbox_read",
    "sandbox_deny",
    "setup_read",
    "container_image",
    "keys.sidebar",
    "keys.quick",
    "keys.command",
    "keys.notifications",
    "keys.terminal",
    "colors.scheme",
];

/// TRIMMED as the value of KEY, a setting of the code agents write: Err(why).
fn code_check(key: &str, trimmed: &str) -> Result<(), String> {
    let (known, choices) = match key {
        "lean_code" => (
            crate::engine::harness::LeanCode::parse(trimmed).is_some(),
            "off, lite, full or ultra",
        ),
        "density" => (
            crate::engine::density::Mode::parse(trimmed).is_some(),
            "off, note or fix",
        ),
        _ => (crate::engine::comments::Mode::parse(trimmed).is_some(), "off or note"),
    };

    if known {
        Ok(())
    } else {
        Err(format!("{key}: {choices}, not {trimmed}"))
    }
}

fn terminals_check(key: &str, trimmed: &str) -> Result<(), String> {
    match key {
        "terminals" if !matches!(trimmed, "right" | "bottom") => {
            Err(format!("terminals: right or bottom, not {trimmed}"))
        }
        "terminals_width" | "terminals_height" if trimmed.parse::<i16>().is_err() => {
            Err(format!("{key}: a number, not {trimmed}"))
        }
        _ => Ok(()),
    }
}

/// Value V of setting KEY (a settings field: `messages`, `keys.sidebar`, `colors.accent` …): Err(why).
pub(crate) fn validate(key: &str, value: &str) -> Result<(), String> {
    let trimmed = value.trim();

    match key {
        "messages" if crate::domain::chat::Look::parse(trimmed).is_none() => Err(format!("messages: bubbles or lines, not {trimmed}")),
        "thoughts" if crate::domain::chat::Thoughts::parse(trimmed).is_none() => Err(format!("thoughts: hidden, folded or open, not {trimmed}")),
        "edits" if crate::engine::edits::Mode::parse(trimmed).is_none() => Err(format!("edits: off, files or diff, not {trimmed}")),
        "lean_code" | "density" | "comments" => code_check(key, trimmed),
        "ports" if crate::infra::portless::Mode::parse(trimmed).is_none() => Err(format!("ports: auto, portless or block, not {trimmed}")),
        "previews" if !matches!(trimmed, "auto" | "kitty" | "iterm2" | "sixel" | "off") => Err(format!("previews: auto, kitty, iterm2, sixel or off, not {trimmed}")),
        "motion" if !matches!(trimmed, "on" | "off") => Err(format!("motion: on or off, not {trimmed}")),
        "rank" | "classify" | "review" | "commit" | "handoff" | "workers" => crate::engine::side_jobs::parse(trimmed).map(|_| ()).map_err(|error| format!("{key}: {error}")),
        "endpoints" => crate::engine::endpoints::parse(trimmed).map(|_| ()).map_err(|error| format!("endpoints: {error}")),
        "sandbox" if crate::infra::sandbox::Tier::parse(trimmed).is_none() => Err(format!("sandbox: os, container, ssh:<host>, provider:<name> or off, not {trimmed}")),
        "network" if !matches!(trimmed, "on" | "allow") => Err(format!("network: on or allow, not {trimmed}")),
        "sandbox_access" if crate::domain::sandbox_access::Template::parse(trimmed).is_none() => Err(format!("sandbox_access: open, read or private, not {trimmed}")),
        "keys.notifications" if trimmed == NOTIFICATIONS_KEY => Ok(()),
        "terminals" | "terminals_width" | "terminals_height" => terminals_check(key, trimmed),
        "keys.sidebar" | "keys.quick" | "keys.notifications" | "keys.terminal" => key_bind(trimmed).map(|_| ()).ok_or_else(|| format!("{key}: F7-F12, ctrl+<letter> or alt+<letter> codehead binds to nothing else (free: ctrl+l …), not {trimmed}")),
        "keys.command" => command_char(trimmed).map(|_| ()).ok_or_else(|| format!("keys.command: 1 symbol (not a letter, digit, space, @ ! # / ~), not {trimmed}")),
        "colors.scheme" if crate::domain::palette::Palette::preset(trimmed).is_none() => {
            Err(format!("colors.scheme: {}, not {trimmed}", crate::domain::palette::PRESETS.iter().map(|preset| preset.0).collect::<Vec<_>>().join(" or ")))
        }
        harness_key if harness_key.starts_with("harness.") => {
            let mut parts = harness_key.splitn(3, '.').skip(1);
            let (name, field) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
            if crate::engine::harnesses::get(name).is_none() {
                return Err(format!("{harness_key}: unknown harness {name}"));
            }

            if !HARNESS_FIELDS.contains(&field) {
                return Err(format!("unknown key {harness_key}"));
            }

            if field == "effort" && !trimmed.is_empty() && !["low", "medium", "high", "xhigh", "max"].contains(&trimmed) {
                return Err(format!("{harness_key}: low, medium, high, xhigh or max, not {trimmed}"));
            }

            Ok(())
        }
        color_key if color_key.starts_with("colors.") && color_key != "colors.scheme" => {
            let name = &color_key["colors.".len()..];
            if !crate::domain::palette::NAMES.contains(&crate::domain::palette::slot_name(name)) {
                return Err(format!("unknown key {color_key}"));
            }

            crate::domain::palette::parse_hex(trimmed).map(|_| ()).ok_or_else(|| format!("{color_key}: #RRGGBB, not {trimmed}"))
        }
        _ => Ok(()),
    }
}

pub(crate) fn validate_alias(name: &str, target: &str) -> Result<(), String> {
    if name.is_empty()
        || !name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "_-.:".contains(character))
        || matches!(name, "." | "..")
    {
        return Err("alias name: use letters, numbers, colon, dot, dash, underscore".into());
    }

    if target.trim().is_empty() || target.contains(['\n', '\r', '\0']) {
        return Err(format!("alias {name}: path required"));
    }

    Ok(())
}

/// The settings, read in place: 0 clone of the file per key press and frame. Tests: None, never the machine's config.
fn owner_file() -> Option<std::sync::RwLockReadGuard<'static, File>> {
    if cfg!(test) {
        return None;
    }

    if CFG.get().is_none() {
        let _ = load();
    }

    CFG.get()?.read().ok()
}

/// The command trigger: $`CODEHEAD_COMMAND_KEY`, else `[keys] command`, else `>`.
pub(crate) fn command_key() -> char {
    let set = env("CODEHEAD_COMMAND_KEY").or_else(|| owner_file()?.command_key.clone());

    set.and_then(|key| command_char(&key)).unwrap_or('>')
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;

mod host_keys;
use host_keys::{NOTIFICATIONS_KEY, command_char, key_bind, key_clash};
pub(crate) use host_keys::{
    host_key_labels, is_quick_key, is_sidebar_key, is_terminal_key, notifications_key, quick_key, refused_key,
    sidebar_key, terminal_key,
};
mod parse;
use parse::parse;
mod layers;
pub(crate) use layers::{Layer, Layers, device_of, layout, layout_of, read_layers, save_layers};
mod document;
pub(crate) use document::{read_file, save_file};
mod prices;
pub(crate) use prices::{Price, Tokens, price_of, prices};
mod values;
use values::env;
pub(crate) use values::{
    Sandbox, apply, code_editor, comments, container_image, default_repo, defaults, density, editor, edits, endpoints,
    expand_aliases, home_repo, lean_code, messages, models_override, notes, ports, prefix, previews, prompt_rows,
    repaint, resolve_alias, sandbox, sandbox_tier, save_plain, side_job, styles, terminals, thoughts,
};

#[cfg(test)]
use document::document;
#[cfg(test)]
use host_keys::{SIDEBAR, host_keys, pressed};
#[cfg(test)]
use layers::{Scope, host_device, overlay, scope, slug, split};
#[cfg(test)]
use values::{alias_path, expand_with, palette_of};
