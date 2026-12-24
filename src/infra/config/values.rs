use super::{BTreeMap, CFG, File, Path, PathBuf, RwLock, expand, get, layout};

/// The plain settings, each key with its field of `File`, listed once for `get` and `set`.
macro_rules! plain_keys {
    ($($key:literal => $field:ident,)*) => {
        impl File {
            /// The value of plain KEY (Some(None): unset). None: KEY is no plain key.
            fn plain(&self, key: &str) -> Option<Option<String>> {
                match key {
                    $($key => Some(self.$field.clone()),)*
                    _ => None,
                }
            }

            /// The field of plain KEY. None: KEY is no plain key.
            fn plain_mut(&mut self, key: &str) -> Option<&mut Option<String>> {
                match key {
                    $($key => Some(&mut self.$field),)*
                    _ => None,
                }
            }
        }
    };
}

plain_keys! {
    "notes" => notes,
    "home" => home,
    "device" => device,
    "repo" => repo,
    "styles" => styles,
    "prefix" => prefix,
    "models" => models,
    "messages" => messages,
    "thoughts" => thoughts,
    "edits" => edits,
    "lean_code" => lean_code,
    "density" => density,
    "comments" => comments,
    "rank" => rank,
    "classify" => classify,
    "review" => review,
    "commit" => commit,
    "handoff" => handoff,
    "workers" => workers,
    "endpoints" => endpoints,
    "editor" => editor,
    "code_editor" => code_editor,
    "terminals" => terminals,
    "terminals_width" => terminals_width,
    "terminals_height" => terminals_height,
    "ports" => ports,
    "previews" => previews,
    "motion" => motion,
    "sandbox" => sandbox,
    "network" => network,
    "network_allow" => network_allow,
    "sandbox_access" => sandbox_access,
    "sandbox_write" => sandbox_write,
    "sandbox_read" => sandbox_read,
    "sandbox_deny" => sandbox_deny,
    "setup_read" => setup_read,
    "container_image" => container_image,
    "keys.sidebar" => sidebar_key,
    "keys.quick" => quick_key,
    "keys.command" => command_key,
    "keys.notifications" => notifications_key,
    "keys.terminal" => terminal_key,
    "colors.scheme" => scheme,
}

/// Setting KEY of F (a settings field), None: unset (the default applies).
impl File {
    pub(crate) fn get(&self, key: &str) -> Option<String> {
        if let Some(value) = self.plain(key) {
            return value;
        }

        if let Some(harness_key) = key.strip_prefix("harness.") {
            let (name, field) = harness_key.split_once('.')?;

            return self.harness.get(name)?.get(field).cloned();
        }

        key.strip_prefix("colors.")
            .and_then(|color| self.colors.get(color).cloned())
    }

    pub(crate) fn set(&mut self, key: &str, value: Option<String>) {
        set_key(self, key, value);
    }
}

/// The palette of F: its scheme ($`CODEHEAD_SCHEME` first) + its color overrides.
pub(crate) fn palette_of(file: &File) -> crate::domain::palette::Palette {
    let scheme = env("CODEHEAD_SCHEME").or_else(|| file.scheme.clone());

    crate::domain::palette::Palette::build(
        Some(scheme.as_deref().unwrap_or(crate::domain::palette::default_preset())),
        file.colors.iter().map(|(key, value)| (key.as_str(), value.as_str())),
    )
}

/// Use the palette and the motion of F ($`CODEHEAD_MOTION` first) from now on.
pub(super) fn look_of(file: &File) {
    let motion = env("CODEHEAD_MOTION").or_else(|| file.motion.clone());

    crate::domain::palette::set_palette(palette_of(file));
    crate::domain::motion::set(motion.is_none_or(|value| value.trim() != "off"));
}

/// The palette again, now that the terminal's background is known (`palette::default_preset`).
pub(crate) fn repaint() {
    crate::domain::palette::set_palette(palette_of(&get()));
}

pub(crate) fn apply(file: File) {
    look_of(&file);
    *CFG.get_or_init(|| RwLock::new(File::default()))
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = file;
}

pub(crate) fn resolve_alias(path: &str) -> Option<PathBuf> {
    alias_path(&get().aliases, path)
}

pub(crate) fn alias_path(aliases: &BTreeMap<String, String>, path: &str) -> Option<PathBuf> {
    let (name, rest) = path.split_once('/')?;
    let target = aliases.get(name)?;

    Some(expand(target).join(rest))
}

/// Expand alias path tokens at send time, retaining punctuation and ordinary text.
pub(crate) fn expand_aliases(text: &str) -> String {
    expand_with(&get().aliases, text)
}

pub(super) fn expand_with(aliases: &BTreeMap<String, String>, text: &str) -> String {
    let boundary = |character: char| character.is_whitespace() || "()[]\"'`<>,".contains(character);
    let mut out = String::new();
    let mut start = 0;

    for (i, ch) in text.char_indices() {
        if boundary(ch) {
            let word = &text[start..i];

            out.push_str(
                &alias_path(aliases, word).map_or_else(|| word.to_string(), |path| path.display().to_string()),
            );
            out.push(ch);
            start = i + ch.len_utf8();
        }
    }

    let word = &text[start..];

    out.push_str(&alias_path(aliases, word).map_or_else(|| word.to_string(), |path| path.display().to_string()));

    out
}

pub(super) fn env(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|text| !text.is_empty())
}

/// The checkout codehead was built in; a downloaded build: the data dir.
pub(super) fn app_dir() -> PathBuf {
    app_dir_of(Path::new(env!("CARGO_MANIFEST_DIR")))
}

pub(super) fn app_dir_of(checkout: &Path) -> PathBuf {
    if checkout.is_dir() {
        checkout.to_path_buf()
    } else {
        crate::engine::data_dir()
    }
}

pub(crate) fn defaults() -> File {
    File {
        notes: Some(app_dir().join("notes").display().to_string()),
        styles: Some(app_dir().join("output-styles").display().to_string()),
        prefix: Some("task".into()),
        messages: Some("bubbles".into()),
        thoughts: Some("hidden".into()),
        edits: Some("diff".into()),
        lean_code: Some("full".into()),
        density: Some("fix".into()),
        comments: Some("note".into()),
        editor: Some("auto".into()),
        code_editor: Some("auto".into()),
        ports: Some("auto".into()),
        previews: Some("auto".into()),
        motion: Some("on".into()),
        sandbox: Some("os".into()),
        network: Some("on".into()),
        sidebar_key: Some("alt+t".into()),
        quick_key: Some("alt+m".into()),
        command_key: Some(">".into()),
        notifications_key: Some(super::NOTIFICATIONS_KEY.into()),
        scheme: Some(crate::domain::palette::default_preset().into()),
        ..File::default()
    }
}

/// $`CODEHEAD_NOTES`, else `notes`, else notes/ of the home repo, else notes/ of the app dir.
pub(crate) fn notes() -> PathBuf {
    env("CODEHEAD_NOTES")
        .map(PathBuf::from)
        .or_else(|| get().notes.as_deref().map(expand))
        .or_else(|| layout().and_then(|layout| Some(layout.parent()?.join("notes"))))
        .unwrap_or_else(|| app_dir().join("notes"))
}

/// The home repo: $`CODEHEAD_HOME_REPO`, else `home`. None: unset or 0 dir.
pub(crate) fn home_repo() -> Option<PathBuf> {
    env("CODEHEAD_HOME_REPO")
        .map(PathBuf::from)
        .or_else(|| get().home.as_deref().filter(|text| !text.is_empty()).map(expand))
        .filter(|path| path.is_dir())
}

/// The new tab's default repo: $`CODEHEAD_REPO`, else `repo`. None: unset or 0 dir.
pub(crate) fn default_repo() -> Option<PathBuf> {
    env("CODEHEAD_REPO")
        .map(PathBuf::from)
        .or_else(|| get().repo.as_deref().filter(|text| !text.is_empty()).map(expand))
        .filter(|path| path.is_dir())
}

/// $`CODEHEAD_STYLES`, else `styles`, else styles/ of home's codehead dir, else output-styles/ of the app dir.
pub(crate) fn styles() -> PathBuf {
    env("CODEHEAD_STYLES")
        .map(PathBuf::from)
        .or_else(|| get().styles.as_deref().map(expand))
        .or_else(|| layout().map(|layout| layout.join("styles")).filter(|dir| dir.is_dir()))
        .unwrap_or_else(|| app_dir().join("output-styles"))
}

/// $`CODEHEAD_PREFIX`, else `prefix`, else "task".
pub(crate) fn prefix() -> String {
    env("CODEHEAD_PREFIX")
        .or_else(|| get().prefix.clone().filter(|text| !text.is_empty()))
        .unwrap_or_else(|| "task".into())
}

/// The Claude Code models the owner set ($`CODEHEAD_MODELS`, `models`). None: unset.
pub(crate) fn models_override() -> Option<Vec<String>> {
    let raw = env("CODEHEAD_MODELS").or_else(|| get().models.clone())?;

    Some(
        raw.split(',')
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .collect(),
    )
}

/// How the thread view shows thoughts: $`CODEHEAD_THOUGHTS`, else `thoughts`, else hidden.
pub(crate) fn thoughts() -> crate::domain::chat::Thoughts {
    env("CODEHEAD_THOUGHTS")
        .or_else(|| get().thoughts.clone())
        .and_then(|value| crate::domain::chat::Thoughts::parse(&value))
        .unwrap_or_default()
}

/// What an agent learns of others' edits: $`CODEHEAD_EDITS`, else `edits`, else diff.
pub(crate) fn edits() -> crate::engine::edits::Mode {
    env("CODEHEAD_EDITS")
        .or_else(|| get().edits.clone())
        .and_then(|value| crate::engine::edits::Mode::parse(&value))
        .unwrap_or_default()
}

/// The code rules of the system prompt: $`CODEHEAD_LEAN_CODE`, else `lean_code`, else full.
pub(crate) fn lean_code() -> crate::engine::harness::LeanCode {
    env("CODEHEAD_LEAN_CODE")
        .or_else(|| get().lean_code.clone())
        .and_then(|value| crate::engine::harness::LeanCode::parse(&value))
        .unwrap_or_default()
}

/// Dense code of an agent: $`CODEHEAD_DENSITY`, else `density`, else fix.
pub(crate) fn density() -> crate::engine::density::Mode {
    env("CODEHEAD_DENSITY")
        .or_else(|| get().density.clone())
        .and_then(|value| crate::engine::density::Mode::parse(&value))
        .unwrap_or_default()
}

/// Long comments of an agent: $`CODEHEAD_COMMENTS`, else `comments`, else note.
pub(crate) fn comments() -> crate::engine::comments::Mode {
    env("CODEHEAD_COMMENTS")
        .or_else(|| get().comments.clone())
        .and_then(|value| crate::engine::comments::Mode::parse(&value))
        .unwrap_or_default()
}

/// Image + pdf previews in the files view: $`CODEHEAD_PREVIEWS`, else `previews`, else `auto`.
pub(crate) fn previews() -> String {
    env("CODEHEAD_PREVIEWS")
        .or_else(|| get().previews.clone())
        .map(|value| value.trim().to_lowercase())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "auto".into())
}

/// The agents' sandbox settings, read from the files now (a long-lived host sees edits).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sandbox {
    /// `os` or `off`.
    pub tier: String,
    /// `network = "allow"`: only the hosts of `allow`.
    pub strict: bool,
    pub allow: Vec<String>,
    /// `sandbox_access`: `open`, `read` or `private` (`domain::sandbox_access::Template`).
    pub access: String,
    pub write: Vec<PathBuf>,
    pub read: Vec<PathBuf>,
    pub deny: Vec<PathBuf>,
    /// `setup_read`: what a setup script reads in its sandbox (relative: to the main checkout).
    pub setup_read: Vec<String>,
}

/// The settings READ, else the LAST that read, else those codehead STARTED with: a typo never drops the owner's rules.
pub(super) fn last_good(read: Result<File, String>, last: &mut Option<File>, started: impl FnOnce() -> File) -> File {
    if let Ok(file) = read {
        *last = Some(file);
    }

    last.get_or_insert_with(started).clone()
}

/// $`CODEHEAD_SANDBOX`, $`CODEHEAD_NETWORK` first, then the files. Tests: the defaults, never the machine's settings.
pub(crate) fn sandbox() -> Sandbox {
    static LAST: std::sync::Mutex<Option<File>> = std::sync::Mutex::new(None);

    let file = if cfg!(test) {
        File::default()
    } else {
        let read = super::read_layers(&super::path()).map(|layers| layers.merged());

        last_good(
            read,
            &mut LAST.lock().unwrap_or_else(std::sync::PoisonError::into_inner),
            get,
        )
    };

    let words = |text: Option<String>| -> Vec<String> {
        text.unwrap_or_default()
            .split(|character: char| character.is_whitespace() || character == ',')
            .filter(|word| !word.is_empty())
            .map(String::from)
            .collect()
    };

    let tier = env("CODEHEAD_SANDBOX").or(file.sandbox).unwrap_or_else(|| "os".into());
    let network = env("CODEHEAD_NETWORK").or(file.network).unwrap_or_default();

    Sandbox {
        tier: tier.trim().to_string(),
        strict: network.trim() == "allow",
        allow: words(file.network_allow),
        access: file.sandbox_access.unwrap_or_default().trim().to_string(),
        write: words(file.sandbox_write).iter().map(|path| expand(path)).collect(),
        read: words(file.sandbox_read).iter().map(|path| expand(path)).collect(),
        deny: words(file.sandbox_deny).iter().map(|path| expand(path)).collect(),
        setup_read: words(file.setup_read),
    }
}

/// `sandbox` of the loaded settings ($`CODEHEAD_SANDBOX` first): `os` or `off`.
pub(crate) fn sandbox_tier() -> String {
    env("CODEHEAD_SANDBOX")
        .or_else(|| get().sandbox.clone())
        .map_or_else(|| "os".into(), |tier| tier.trim().to_string())
}

/// The image of `sandbox = "container"` when the repo has 0 `.devcontainer/`.
pub(crate) fn container_image() -> String {
    get()
        .container_image
        .clone()
        .map(|image| image.trim().to_string())
        .filter(|image| !image.is_empty())
        .unwrap_or_else(|| crate::infra::sandbox::container::DEFAULT_IMAGE.into())
}

/// Dev server ports: $`CODEHEAD_PORTS`, else `ports`, else auto.
pub(crate) fn ports() -> crate::infra::portless::Mode {
    env("CODEHEAD_PORTS")
        .or_else(|| get().ports.clone())
        .and_then(|value| crate::infra::portless::Mode::parse(&value))
        .unwrap_or_default()
}

/// The `editor` setting (None: unset; `auto` applies).
pub(crate) fn editor() -> Option<String> {
    get().editor.clone().filter(|value| !value.is_empty())
}

/// The code tab's editor: $`CODEHEAD_CODE_EDITOR`, else `code_editor`, else `auto`.
pub(crate) fn code_editor() -> String {
    env("CODEHEAD_CODE_EDITOR")
        .or_else(|| get().code_editor.clone())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "auto".into())
}

/// Where the code tab's terminals are: (at the bottom, columns wider, rows higher).
pub(crate) fn terminals() -> (bool, i16, i16) {
    let Some(file) = super::owner_file() else {
        return (false, 0, 0);
    };

    let number = |value: &Option<String>| value.as_deref().and_then(|text| text.trim().parse().ok()).unwrap_or(0);

    (
        file.terminals.as_deref().is_some_and(|place| place.trim() == "bottom"),
        number(&file.terminals_width),
        number(&file.terminals_height),
    )
}

/// Saves plain settings, each (key, value), over what the files hold now, and applies them.
pub(crate) fn save_plain(pairs: &[(&str, String)]) -> Result<(), String> {
    if super::owner_file().is_none() {
        return Err("The settings are not readable: this holds until you leave.".to_string());
    }

    let layers = super::read_layers(&super::path())?;
    let mut file = layers.merged();

    for (key, value) in pairs {
        super::validate(key, value)?;
        file.set(key, Some(value.clone()));
    }

    super::save_layers(&layers, &file)?;
    apply(file);

    Ok(())
}

/// OpenAI-compatible servers besides the presets: $`CODEHEAD_ENDPOINTS`, else `endpoints`.
pub(crate) fn endpoints() -> Option<String> {
    env("CODEHEAD_ENDPOINTS").or_else(|| get().endpoints.clone())
}

/// The setting of side job KEY: $`CODEHEAD_<KEY>`, else the files. None: the 1st installed harness runs the job.
pub(crate) fn side_job(key: &str) -> Option<String> {
    let value = env(&format!("CODEHEAD_{}", key.to_uppercase())).or_else(|| get().get(key));

    let legacy = || {
        (key == "classify")
            .then(|| env("CODEHEAD_RANK").or_else(|| get().rank.clone()))
            .flatten()
    };

    value
        .or_else(legacy)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Text rows of the empty thread prompt: $`CODEHEAD_PROMPT_ROWS` (min. 1). None: sized from the screen's rows.
pub(crate) fn prompt_rows() -> Option<u16> {
    static ROWS: std::sync::OnceLock<Option<u16>> = std::sync::OnceLock::new();

    *ROWS.get_or_init(|| {
        env("CODEHEAD_PROMPT_ROWS")
            .and_then(|value| value.trim().parse::<u16>().ok())
            .map(|rows| rows.max(1))
    })
}

/// How the thread view draws messages: $`CODEHEAD_MESSAGES`, else `messages`, else bubbles.
pub(crate) fn messages() -> crate::domain::chat::Look {
    env("CODEHEAD_MESSAGES")
        .or_else(|| get().messages.clone())
        .and_then(|message| crate::domain::chat::Look::parse(&message))
        .unwrap_or_default()
}

fn set_key(file: &mut File, key: &str, value: Option<String>) {
    if let Some(slot) = file.plain_mut(key) {
        *slot = value;
        return;
    }

    if key.starts_with("harness.") {
        set_harness_field(file, value, key);
        return;
    }

    if let Some(color) = key.strip_prefix("colors.") {
        match value {
            Some(value) => file.colors.insert(color.to_string(), value),
            None => file.colors.remove(color),
        };
    }
}

fn set_harness_field(file: &mut File, value: Option<String>, harness_key: &str) {
    let Some((name, field)) = harness_key["harness.".len()..].split_once('.') else {
        return;
    };

    match value {
        Some(value) => {
            file.harness
                .entry(name.to_string())
                .or_default()
                .insert(field.to_string(), value);
        }
        None => {
            remove_harness_field(file, name, field);
        }
    }
}

fn remove_harness_field(file: &mut File, name: &str, field: &str) {
    if let Some(fields) = file.harness.get_mut(name) {
        fields.remove(field);

        if fields.is_empty() {
            file.harness.remove(name);
        }
    }
}
