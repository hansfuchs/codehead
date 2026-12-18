//! Settings: ~/.config/codehead.toml ($`CODEHEAD_CONFIG` overrides the path); with a home repo that
//! has its codehead dir also `<home>/codehead/settings.toml` (shared) and
//! `<home>/codehead/devices/<device>.toml` (this device). Per key: env var first, then the files
//! (device, shared, codehead.toml), then the built-in default.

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
    /// What an agent learns of edits in its worktree since its last turn, not its own: `off`,
    /// `files` or `diff` (default).
    pub edits: Option<String>,
    /// How hard the system prompt pushes for the smallest complete change: `off`, `lite`,
    /// `full` (default) or `ultra`.
    pub lean_code: Option<String>,
    /// Blank lines between the steps of an agent's added code: `off`, `note` (tells the agent)
    /// or `fix` (default: inserts them after its turn).
    pub density: Option<String>,
    /// Old name of `classify`: `claude:<model>` or `off`.
    pub rank: Option<String>,
    /// Side jobs (`engine::side_jobs::Spec`): the changes view classifier (tabs + order), the
    /// reviewer, commit drafts, handoff documents, the `workers` tool. Unset: the 1st installed
    /// harness, its cheapest model.
    pub classify: Option<String>,
    pub review: Option<String>,
    pub commit: Option<String>,
    pub handoff: Option<String>,
    pub workers: Option<String>,
    /// OpenAI-compatible servers besides the presets (`engine::endpoints`): `name=url, …`.
    pub endpoints: Option<String>,
    /// The IDE: `auto` (default), a command name (code, cursor, zed, idea …) or a path.
    pub editor: Option<String>,
    /// The editor of the code tab (`features::code`): `auto` (default: hx, then nvim),
    /// `off`, `hx`, `nvim` or a command line.
    pub code_editor: Option<String>,
    /// Dev server ports: `auto` (default: portless when on PATH), `portless`, `block`.
    pub ports: Option<String>,
    /// Files view image + pdf previews: `auto` (default: the protocol from the terminal's env),
    /// `kitty`, `iterm2`, `sixel`, or `off`.
    pub previews: Option<String>,
    /// Animations: `on` (default) or `off` (`domain::motion`).
    pub motion: Option<String>,
    /// The agents' sandbox (`infra::sandbox::Tier`): `os` (default: bubblewrap / Seatbelt
    /// around every harness), `container`, `ssh:<host>`, `provider:<name>` or `off`.
    pub sandbox: Option<String>,
    /// The image of `sandbox = "container"` when the repo has 0 `.devcontainer/`.
    pub container_image: Option<String>,
    /// Sandboxed network: `on` (default) or `allow` (only the hosts of `network_allow`).
    pub network: Option<String>,
    /// Hosts of `network = "allow"`, space or comma separated (`crates.io *.npmjs.org`,
    /// `localhost:4000`: that port only).
    pub network_allow: Option<String>,
    /// What agents get outside their thread's checkouts: `open` (default: read + write),
    /// `read` (read only) or `private` (other repos hidden).
    pub sandbox_access: Option<String>,
    /// More paths sandboxed agents write in, space separated.
    pub sandbox_write: Option<String>,
    /// More paths sandboxed agents only read, space separated.
    pub sandbox_read: Option<String>,
    /// More paths 0 sandboxed agent reads, space separated.
    pub sandbox_deny: Option<String>,
    /// Paths a worktree's setup script reads in its sandbox (`.env` of the main checkout),
    /// space separated; relative: to the main checkout. Default: none.
    pub setup_read: Option<String>,
    /// `[keys] sidebar`: hides, shows the threads sidebar (alt+t, on every screen).
    pub sidebar_key: Option<String>,
    /// `[keys] quick`: the quick modal (alt+m, on every screen).
    pub quick_key: Option<String>,
    /// `[keys] command`: the char that opens the command dropdown (`>`).
    pub command_key: Option<String>,
    /// `[keys] notifications`: the notifications list (ctrl+n, outside the code tab's editor).
    pub notifications_key: Option<String>,
    /// `[keys] next`: the next thread that waits for the owner (alt+n, outside the code tab's editor).
    pub next_key: Option<String>,
    /// `[colors] scheme`: a preset (`palette::PRESETS`).
    pub scheme: Option<String>,
    /// `[colors]` overrides: color name (`theme::NAMES`, or an old name of `theme::ALIASES`) → `#RRGGBB`.
    pub colors: BTreeMap<String, String>,
    pub aliases: BTreeMap<String, String>,
    /// `[harness.<name>]`: defaults of a harness's agents (`HARNESS_FIELDS`) → value.
    pub harness: BTreeMap<String, BTreeMap<String, String>>,
    /// `[prices."<model>"]`: $ per 1M tokens of a model (`config_prices`). Saves leave the
    /// table's text as it is.
    pub prices: BTreeMap<String, Price>,
}

/// Fields of a `[harness.<name>]` table: the model, effort (Claude Code), the ACP command,
/// extra arguments (Claude Code).
pub(crate) const HARNESS_FIELDS: [&str; 6] = ["model", "effort", "command", "args", "side", "subagent"];

/// The model of side jobs (`engine::side_jobs`) on HARNESS: `harness.<name>.side`, else
/// the cheapest model codehead knows of it (Claude: haiku), else None (the harness's default).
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

/// ~/.cache/codehead: snapshots, seen marks. A data dir in temp (tests, a test's host): its
/// cache beside it, never the owner's (a test's 1-card snapshot was the owner's next sidebar list).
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
const PLAIN_KEYS: [&str; 39] = [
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
    "rank",
    "classify",
    "review",
    "commit",
    "handoff",
    "workers",
    "endpoints",
    "editor",
    "code_editor",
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
    "keys.next",
    "colors.scheme",
];

/// Value V of setting KEY (a settings field: `messages`, `keys.sidebar`, `colors.accent` …): Err(why).
pub(crate) fn validate(key: &str, value: &str) -> Result<(), String> {
    let trimmed = value.trim();

    match key {
        "messages" if crate::domain::chat::Look::parse(trimmed).is_none() => Err(format!("messages: bubbles or lines, not {trimmed}")),
        "thoughts" if crate::domain::chat::Thoughts::parse(trimmed).is_none() => Err(format!("thoughts: hidden, folded or open, not {trimmed}")),
        "edits" if crate::engine::edits::Mode::parse(trimmed).is_none() => Err(format!("edits: off, files or diff, not {trimmed}")),
        "lean_code" if crate::engine::harness::LeanCode::parse(trimmed).is_none() => Err(format!("lean_code: off, lite, full or ultra, not {trimmed}")),
        "density" if crate::engine::density::Mode::parse(trimmed).is_none() => Err(format!("density: off, note or fix, not {trimmed}")),
        "ports" if crate::infra::portless::Mode::parse(trimmed).is_none() => Err(format!("ports: auto, portless or block, not {trimmed}")),
        "previews" if !matches!(trimmed, "auto" | "kitty" | "iterm2" | "sixel" | "off") => Err(format!("previews: auto, kitty, iterm2, sixel or off, not {trimmed}")),
        "motion" if !matches!(trimmed, "on" | "off") => Err(format!("motion: on or off, not {trimmed}")),
        "rank" | "classify" | "review" | "commit" | "handoff" | "workers" => crate::engine::side_jobs::parse(trimmed).map(|_| ()).map_err(|error| format!("{key}: {error}")),
        "endpoints" => crate::engine::endpoints::parse(trimmed).map(|_| ()).map_err(|error| format!("endpoints: {error}")),
        "sandbox" if crate::infra::sandbox::Tier::parse(trimmed).is_none() => Err(format!("sandbox: os, container, ssh:<host>, provider:<name> or off, not {trimmed}")),
        "network" if !matches!(trimmed, "on" | "allow") => Err(format!("network: on or allow, not {trimmed}")),
        "sandbox_access" if crate::domain::sandbox_access::Template::parse(trimmed).is_none() => Err(format!("sandbox_access: open, read or private, not {trimmed}")),
        "keys.notifications" if trimmed == NOTIFICATIONS_KEY => Ok(()),
        "keys.sidebar" | "keys.quick" | "keys.notifications" | "keys.next" => key_bind(trimmed).map(|_| ()).ok_or_else(|| format!("{key}: F7-F12, ctrl+<letter> or alt+<letter> codehead binds to nothing else (free: ctrl+l …), not {trimmed}")),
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

/// A key of the keyboard as a setting: `F2`, `ctrl+p`, `alt+m`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Bind {
    pub code: ratatui::crossterm::event::KeyCode,
    pub mods: ratatui::crossterm::event::KeyModifiers,
    /// As the hints show it.
    pub label: String,
}

impl Bind {
    pub(crate) fn parse(text: &str) -> Option<Bind> {
        use ratatui::crossterm::event::{KeyCode, KeyModifiers};
        let trimmed = text.trim();
        let lower = trimmed.to_ascii_lowercase();
        if let Some(number) = lower
            .strip_prefix('f')
            .and_then(|number_text| number_text.parse::<u8>().ok())
            .filter(|number| (1..=12).contains(number))
        {
            return Some(Bind {
                code: KeyCode::F(number),
                mods: KeyModifiers::NONE,
                label: format!("F{number}"),
            });
        }

        let (mods, rest, name) = if let Some(after_ctrl) = lower.strip_prefix("ctrl+") {
            (KeyModifiers::CONTROL, after_ctrl, "ctrl")
        } else {
            (KeyModifiers::ALT, lower.strip_prefix("alt+")?, "alt")
        };

        let mut chars = rest.chars();
        let character = chars.next().filter(char::is_ascii_lowercase)?;

        chars.next().is_none().then(|| Bind {
            code: KeyCode::Char(character),
            mods,
            label: format!("{name}+{character}"),
        })
    }

    /// K is this key.
    pub(crate) fn matches(&self, key: &ratatui::crossterm::event::KeyEvent) -> bool {
        use ratatui::crossterm::event::{KeyCode, KeyModifiers};
        let core = KeyModifiers::CONTROL | KeyModifiers::ALT;

        // ⌘ (kitty protocol: super) = ctrl: cmd+p as ctrl+p
        let mut mods = key.modifiers;

        if mods.contains(KeyModifiers::SUPER) {
            mods.insert(KeyModifiers::CONTROL);
        }

        match (self.code, key.code) {
            (KeyCode::Char(agent), KeyCode::Char(bytes)) => {
                agent == bytes.to_ascii_lowercase() && mods.intersection(core) == self.mods
            }
            (bound, pressed) => bound == pressed && mods.intersection(core) == self.mods,
        }
    }
}

/// The command trigger of S: 1 symbol, not a trigger of its own (@ agents, ! shell, # shortcuts,
/// / ~ paths).
fn command_char(text: &str) -> Option<char> {
    let mut character = text.trim().chars();
    let ch = character.next()?;

    (character.next().is_none() && !ch.is_alphanumeric() && !ch.is_whitespace() && !"@!#/~".contains(ch)).then_some(ch)
}

/// Keys codehead binds itself: a sidebar / quick key on 1 of them never fires or hides a built-in.
const TAKEN: [&str; 28] = [
    "ctrl+a", "ctrl+b", "ctrl+c", "ctrl+d", "ctrl+e", "ctrl+f", "ctrl+g", "ctrl+k", "ctrl+m", "ctrl+n", "ctrl+o",
    "ctrl+q", "ctrl+r", "ctrl+s", "ctrl+t", "ctrl+u", "ctrl+v", "ctrl+w", "ctrl+x", "ctrl+y", "ctrl+z", "ctrl+.", "F1",
    "F2", "F3", "F4", "F5", "F6",
];

/// A sidebar / quick key of S: a valid key codehead binds to nothing else (alt+b/d/f: word keys too).
fn key_bind(text: &str) -> Option<Bind> {
    Bind::parse(text).filter(|candidate| {
        !TAKEN.contains(&candidate.label.as_str()) && !matches!(candidate.label.as_str(), "alt+b" | "alt+d" | "alt+f")
    })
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

/// A key codehead keeps from every field and from the code tab's editor.
struct HostKey {
    /// Its variable, then the name it had in older versions (the sidebar's key opened the menu).
    vars: &'static [&'static str],
    field: fn(&File) -> &Option<String>,
    default: &'static str,
    /// The default of older versions: an alias; in the editor only the sidebar's.
    older: &'static str,
}

impl HostKey {
    /// The variable that is set, its value.
    fn env_override(&self) -> Option<(&'static str, String)> {
        self.vars.iter().find_map(|var| Some((*var, env(var)?)))
    }
}

/// The sidebar's key, the quick modal's.
const HOST_KEYS: [HostKey; 2] = [
    HostKey {
        vars: &["CODEHEAD_SIDEBAR_KEY", "CODEHEAD_MENU_KEY"],
        field: |file| &file.sidebar_key,
        default: "alt+t",
        older: "ctrl+p",
    },
    HostKey {
        vars: &["CODEHEAD_QUICK_KEY"],
        field: |file| &file.quick_key,
        default: "alt+m",
        older: "ctrl+i",
    },
];
const SIDEBAR: usize = 0;
const QUICK: usize = 1;

/// The settings, read in place: a clone of the whole file per key press and frame else. Tests:
/// None, never the machine's config.
fn owner_file() -> Option<std::sync::RwLockReadGuard<'static, File>> {
    if cfg!(test) {
        return None;
    }

    if CFG.get().is_none() {
        let _ = load();
    }

    CFG.get()?.read().ok()
}

/// The 2 keys as the owner set them.
fn set_keys() -> [Option<Bind>; 2] {
    let Some(file) = owner_file() else {
        return [None, None];
    };

    HOST_KEYS.map(|key| {
        key.env_override()
            .map(|(_, text)| text)
            .or_else(|| (key.field)(&file).clone())
            .and_then(|text| key_bind(&text))
    })
}

/// The keys of SET, a default for each one not set: never the key of the other (on its default:
/// the 2 defaults swap; both set to 1 key: the sidebar's, the quick modal gets a default).
fn host_keys([sidebar, quick]: [Option<Bind>; 2]) -> [Bind; 2] {
    let taken = |key: Option<&Bind>, label: &str| key.is_some_and(|bind| bind.label == label);
    let quick = quick.filter(|bind| !taken(sidebar.as_ref(), &bind.label));

    let free = |own: usize, other: Option<&Bind>| {
        let swap = taken(other, HOST_KEYS[own].default);
        let key = &HOST_KEYS[if swap { 1 - own } else { own }];

        Bind::parse(key.default).expect("default key parses")
    };

    [
        sidebar.clone().unwrap_or_else(|| free(SIDEBAR, quick.as_ref())),
        quick.unwrap_or_else(|| free(QUICK, sidebar.as_ref())),
    ]
}

/// KEY is key OWN of SET, or its older one while the owner set none.
fn pressed(set: [Option<Bind>; 2], own: usize, key: &ratatui::crossterm::event::KeyEvent) -> bool {
    let alias = set[own].is_none();
    let binds = host_keys(set);

    binds[own].matches(key)
        || (alias
            && Bind::parse(HOST_KEYS[own].older).is_some_and(|older| older.matches(key))
            && !binds[1 - own].matches(key))
}

/// The sidebar's key: $`CODEHEAD_SIDEBAR_KEY`, else `[keys] sidebar`, else alt+t.
pub(crate) fn sidebar_key() -> Bind {
    let [sidebar, _] = host_keys(set_keys());

    sidebar
}

/// The quick modal's key: $`CODEHEAD_QUICK_KEY`, else `[keys] quick`, else alt+m.
pub(crate) fn quick_key() -> Bind {
    let [_, quick] = host_keys(set_keys());

    quick
}

/// The labels of the sidebar's key and the quick modal's.
pub(crate) fn host_key_labels() -> [String; 2] {
    host_keys(set_keys()).map(|bind| bind.label)
}

/// KEY is the sidebar's: ctrl+p too while `sidebar` is not set.
pub(crate) fn is_sidebar_key(key: &ratatui::crossterm::event::KeyEvent) -> bool {
    pressed(set_keys(), SIDEBAR, key)
}

/// KEY is the quick modal's outside an editor: ctrl+i too while `quick` is not set.
pub(crate) fn is_quick_key(key: &ratatui::crossterm::event::KeyEvent) -> bool {
    pressed(set_keys(), QUICK, key)
}

const NOTIFICATIONS_KEY: &str = "ctrl+n";

/// The key of the notifications list: `[keys] notifications`, else ctrl+n (also when the sidebar
/// or the quick modal has that key).
pub(crate) fn notifications_key() -> Bind {
    owner_file()
        .and_then(|file| file.notifications_key.as_deref().and_then(key_bind))
        .filter(|bind| !host_key_labels().contains(&bind.label))
        .unwrap_or_else(|| Bind::parse(NOTIFICATIONS_KEY).expect("default key parses"))
}

/// The default, then what takes its place: 1 more than the keys that can be on them (the
/// sidebar's, the quick modal's, the notifications').
const NEXT_KEYS: [&str; 4] = ["alt+n", "F8", "F9", "F12"];

/// The key to the next thread that waits for the owner: `[keys] next`, else alt+n; one that
/// another key of codehead is on yields.
pub(crate) fn next_key() -> Bind {
    let set = owner_file().and_then(|file| file.next_key.as_deref().and_then(key_bind));
    let notifications = notifications_key();

    free_next_key(set, |bind| {
        let key = ratatui::crossterm::event::KeyEvent::new(bind.code, bind.mods);

        is_sidebar_key(&key) || is_quick_key(&key) || notifications.matches(&key)
    })
}

/// SET, else the 1st of `NEXT_KEYS`, that is not TAKEN.
fn free_next_key(set: Option<Bind>, taken: impl Fn(&Bind) -> bool) -> Bind {
    set.into_iter()
        .chain(NEXT_KEYS.iter().filter_map(|text| Bind::parse(text)))
        .find(|bind| !taken(bind))
        .expect("1 default more than the keys that take them")
}

/// Why a key of the environment does not count (a settings file with one does not load).
pub(crate) fn refused_key() -> Option<String> {
    ["keys.sidebar", "keys.quick"]
        .iter()
        .zip(&HOST_KEYS)
        .find_map(|(name, key)| {
            let (var, value) = key.env_override()?;

            validate(name, &value).err().map(|error| format!("${var}: {error}"))
        })
}

/// The command trigger: $`CODEHEAD_COMMAND_KEY`, else `[keys] command`, else `>`.
pub(crate) fn command_key() -> char {
    let set = if cfg!(test) {
        None
    } else {
        env("CODEHEAD_COMMAND_KEY").or_else(|| load().ok()?.command_key)
    };

    set.and_then(|key| command_char(&key)).unwrap_or('>')
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;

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
    Sandbox, apply, code_editor, container_image, default_repo, defaults, density, editor, edits, endpoints,
    expand_aliases, home_repo, lean_code, messages, models, models_override, notes, ports, prefix, previews,
    prompt_rows, repaint, resolve_alias, sandbox, sandbox_tier, side_job, styles, thoughts,
};

#[cfg(test)]
use document::document;
#[cfg(test)]
use layers::{Scope, host_device, overlay, scope, slug, split};
#[cfg(test)]
use values::{alias_path, expand_with, palette_of};
