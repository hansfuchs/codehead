//! The keys codehead keeps for itself on every screen: their settings, defaults and clashes.

use super::{File, env, owner_file, validate};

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

/// The command trigger: 1 symbol that is not a trigger of its own (@ agents, ! shell, # shortcuts, / ~ paths).
pub(super) fn command_char(text: &str) -> Option<char> {
    let mut character = text.trim().chars();
    let ch = character.next()?;

    (character.next().is_none() && !ch.is_alphanumeric() && !ch.is_whitespace() && !"@!#/~".contains(ch)).then_some(ch)
}

/// Keys codehead binds itself: a sidebar / quick key on 1 of them never fires or hides a built-in.
const TAKEN: [&str; 27] = [
    "ctrl+a", "ctrl+b", "ctrl+c", "ctrl+d", "ctrl+e", "ctrl+f", "ctrl+g", "ctrl+k", "ctrl+m", "ctrl+n", "ctrl+o",
    "ctrl+q", "ctrl+r", "ctrl+s", "ctrl+u", "ctrl+v", "ctrl+w", "ctrl+x", "ctrl+y", "ctrl+z", "ctrl+.", "F1", "F2",
    "F3", "F4", "F5", "F6",
];

/// A sidebar / quick key of S: a valid key codehead binds to nothing else (alt+b/d/f: word keys too).
pub(super) fn key_bind(text: &str) -> Option<Bind> {
    Bind::parse(text).filter(|candidate| {
        !TAKEN.contains(&candidate.label.as_str()) && !matches!(candidate.label.as_str(), "alt+b" | "alt+d" | "alt+f")
    })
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
pub(super) const SIDEBAR: usize = 0;
const QUICK: usize = 1;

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

/// The 2 keys, a default for each one not set, never both the same. Both set to 1 key: the quick modal gets a default.
pub(super) fn host_keys([sidebar, quick]: [Option<Bind>; 2]) -> [Bind; 2] {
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
pub(super) fn pressed(set: [Option<Bind>; 2], own: usize, key: &ratatui::crossterm::event::KeyEvent) -> bool {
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

pub(super) const NOTIFICATIONS_KEY: &str = "ctrl+n";

/// The key of the notifications list, else ctrl+n: also when the sidebar or the quick modal has that key.
pub(crate) fn notifications_key() -> Bind {
    owner_file()
        .and_then(|file| file.notifications_key.as_deref().and_then(key_bind))
        .filter(|bind| !host_key_labels().contains(&bind.label))
        .unwrap_or_else(|| Bind::parse(NOTIFICATIONS_KEY).expect("default key parses"))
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

/// The code tab's terminal key: the setting, the default, the key when another setting has that one.
const TERMINAL: &str = "keys.terminal";
const TERMINAL_KEY: &str = "ctrl+t";
const TERMINAL_SPARE: &str = "F9";

/// From the editor to the terminal and back: `[keys] terminal`, else ctrl+t.
pub(crate) fn terminal_key() -> Bind {
    let set = owner_file().and_then(|file| file.terminal_key.clone());
    let [sidebar, quick] = host_key_labels();
    let taken = [sidebar, quick, notifications_key().label];

    [set.as_deref(), Some(TERMINAL_KEY)]
        .into_iter()
        .flatten()
        .filter_map(key_bind)
        .find(|bind| !taken.contains(&bind.label))
        .unwrap_or_else(|| Bind::parse(TERMINAL_SPARE).expect("spare key parses"))
}

/// With shift the key stays the program's.
pub(crate) fn is_terminal_key(key: &ratatui::crossterm::event::KeyEvent) -> bool {
    use ratatui::crossterm::event::{KeyCode, KeyModifiers};

    !key.modifiers.contains(KeyModifiers::SHIFT)
        && !matches!(key.code, KeyCode::Char(letter) if letter.is_ascii_uppercase())
        && terminal_key().matches(key)
}

/// Why the terminal key of FILE does not count: another setting has it.
pub(super) fn key_clash(file: &File) -> Option<String> {
    let label = |setting: &str, default: &str| {
        file.get(setting)
            .and_then(|text| Bind::parse(&text))
            .map_or_else(|| default.to_string(), |bind| bind.label)
    };

    let older = |setting: &str, key: usize| match file.get(setting) {
        Some(_) => String::new(),
        None => HOST_KEYS[key].older.into(),
    };

    // a default another setting took moves to its spare key
    file.get(TERMINAL)?;

    let own = label(TERMINAL, TERMINAL_KEY);

    [
        ("the watch key", "alt+w".into()),
        ("keys.sidebar", label("keys.sidebar", "alt+t")),
        ("keys.quick", label("keys.quick", "alt+m")),
        ("keys.sidebar", older("keys.sidebar", SIDEBAR)),
        ("keys.quick", older("keys.quick", QUICK)),
        ("keys.notifications", label("keys.notifications", NOTIFICATIONS_KEY)),
    ]
    .iter()
    .find(|(_, taken)| *taken == own)
    .map(|(name, _)| format!("{TERMINAL}: {own} is {name}"))
}
