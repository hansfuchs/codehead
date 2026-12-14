//! What of the owner's $HOME a sandbox policy must find (`policy::build`): the scripts
//! the harnesses' own configs run, Codex's own home, the cache dirs the tools make.

use std::path::{Path, PathBuf};

use super::paths::{BUILT_LATER, CACHES};

/// Dirs the secret scan skips by name, anywhere: build output and package trees, 0 key there.
/// By name, not by `.gitignore`: 1 git call per dir would cost more than the walk.
pub(super) const SCAN_SKIPS: [&str; 18] = [
    ".git",
    "node_modules",
    "target",
    ".svelte-kit",
    "dist",
    "build",
    ".turbo",
    ".next",
    ".sst",
    ".tsbuild",
    "coverage",
    ".output",
    ".vercel",
    "__pycache__",
    ".venv",
    ".gradle",
    "Pods",
    "DerivedData",
];

/// Dirs of $HOME the secret scan skips (besides `CACHES` and `SECRETS`): toolchains, caches.
const HOME_SKIPS: [&str; 5] = [".cache", ".rustup", "go", ".bun/install/cache", "Library/Caches"];

/// Extensions of data files: a login-named file with one of these (or none) holds a login.
const DATA_EXTENSIONS: [&str; 15] = [
    "json", "yaml", "yml", "toml", "ini", "conf", "cfg", "txt", "xml", "plist", "db", "sqlite", "enc", "gpg", "asc",
];

/// What an agent reading $HOME must not reach, at any depth (big tool trees skipped): the
/// owner's sockets (a tool's server outside the sandbox: a file sync tool that uploads or writes
/// files) and key files (`*.pem`, `*.pfx`, `id_*`, `*secret*`, `credentials*`, `session`, …).
/// KEEP: what the sandbox writes (its checkouts, the harness's state): its own files stay.
pub(crate) fn home_secrets(home: &Path, keep: &[PathBuf]) -> Vec<PathBuf> {
    super::home_scan::found_in(home)
        .into_iter()
        .filter(|path| !keep.iter().any(|kept| path.starts_with(kept)))
        .collect()
}

/// The dirs of HOME the secret scan never enters: toolchains, caches, dirs hidden whole.
pub(super) fn scan_skips(home: &Path) -> Vec<PathBuf> {
    HOME_SKIPS
        .iter()
        .chain(&CACHES)
        .chain(&crate::infra::sandbox::SECRETS)
        .map(|name| home.join(name))
        .collect()
}

/// PATH (of type KIND) is the owner's socket or a key-named file.
pub(super) fn hidden_file(path: &Path, kind: std::fs::FileType) -> bool {
    use std::os::unix::fs::FileTypeExt;

    (kind.is_socket() && own(path)) || (kind.is_file() && secret_name(path))
}

/// PATH belongs to this user (a socket of another user's tool: not the owner's to hide).
fn own(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;

    // SAFETY: getuid(2) only reads the process's user id
    let uid = unsafe { libc::getuid() };

    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.uid() == uid)
}

/// PATH's name says it holds a key or a login.
pub(super) fn secret_name(path: &Path) -> bool {
    let name = path
        .file_name()
        .map_or_default(|name| name.to_string_lossy().to_lowercase());
    let extension = path
        .extension()
        .map_or_default(|extension| extension.to_string_lossy().to_lowercase());
    let key_file = ["pem", "key", "pfx", "p12", "jks", "keystore", "ppk", "ovpn"].contains(&extension.as_str());
    let ssh_key = name.starts_with("id_") && extension.is_empty();

    // `.env`, `.env.production`, `.env.keys`: never `.env.example`
    let env = name.starts_with(".env") && !["example", "sample", "template"].contains(&extension.as_str());

    // a login is data (`client_secret_….json`, `credentials`, `github-token`), never source
    // code: `oauth.ts`, `token.go` in 10 worktrees once hid 26k files, the Seatbelt profile
    // went past ARG_MAX and every spawn failed (E2BIG)
    let data = extension.is_empty() || DATA_EXTENSIONS.contains(&extension.as_str());
    let login = data
        && (name.contains("secret")
            || name.contains("oauth")
            || name.ends_with("token")
            || name.starts_with("credentials"));

    // public: CA bundles (`certifi/cacert.pem`), media named like a secret (`Secret.mp4`)
    let public = ["cacert", "ca-bundle", "ca-certificates"]
        .iter()
        .any(|bundle| name.starts_with(bundle))
        || ["mp4", "mkv", "mp3", "flac", "jpg", "png", "webm"].contains(&extension.as_str());

    !public && (key_file || ssh_key || env || login || name == "session")
}

/// The scripts Claude Code's SETTINGS run (its status line, its hooks): a protected
/// `settings.json` that runs `~/.claude/statusline.sh` runs whatever the agent writes there.
pub(super) fn claude_scripts(settings: &Path, home: &Path) -> Vec<PathBuf> {
    let Some(config) = std::fs::read(settings)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
    else {
        return Vec::new();
    };

    let hooks = config["hooks"]
        .as_object()
        .into_iter()
        .flat_map(|events| events.values());
    let commands = hooks
        .filter_map(serde_json::Value::as_array)
        .flatten()
        .filter_map(|matcher| matcher["hooks"].as_array())
        .flatten()
        .chain(std::iter::once(&config["statusLine"]))
        .filter_map(|hook| hook["command"].as_str());

    // every path word: the program, or the script a shell runs (`bash ~/.claude/x.sh`)
    commands
        .flat_map(str::split_whitespace)
        .map(|word| word.trim_matches(['"', '\'']))
        .map(
            |word| match word.strip_prefix("~/").or_else(|| word.strip_prefix("$HOME/")) {
                Some(rest) => home.join(rest),
                None => PathBuf::from(word),
            },
        )
        .filter(|path| path.is_absolute() && path.is_file())
        // a script in a dir of its own in `~/.claude` (`hud/index.js`): its dir, the modules it
        // imports
        .map(|path| match path.parent() {
            Some(dir) if dir.starts_with(home.join(".claude")) && dir != home.join(".claude") => dir.to_path_buf(),
            _ => path,
        })
        .collect()
}

/// Codex's programs in a codex home of its own (a writable state dir: `$CODEX_HOME`, each codex
/// account's): its config (MCP servers, `notify`), hooks, rules (approved commands),
/// instructions.
pub(super) fn codex_home_programs() -> Vec<PathBuf> {
    let accounts = crate::engine::accounts::names("codex");

    std::env::var_os("CODEX_HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .into_iter()
        .chain(accounts.iter().map(|name| crate::engine::accounts::dir("codex", name)))
        .flat_map(|home| ["config.toml", "hooks.json", "rules", "AGENTS.md"].map(|name| home.join(name)))
        .collect()
}

/// The cache and layer dirs of the tools HOME has (their parent dir there), made: a missing one
/// gets 0 bind, so a tool could not write its cache, or would write past its layer. 0 new dir
/// right in a shared one (`~/.cache/pre-commit`, `~/.local/share/uv`) for a tool not here.
pub(super) fn ensure_caches(home: &Path) {
    for path in CACHES.iter().chain(BUILT_LATER.iter()) {
        let Some((parent, _)) = path.rsplit_once('/') else {
            continue;
        };

        if ![".cache", ".local/share", "Library/Caches"].contains(&parent) && home.join(parent).is_dir() {
            let _ = std::fs::create_dir_all(home.join(path));
        }
    }
}

/// HARNESS's state dirs under HOME, made when missing (a file: only when there), and the dir
/// of its codex ACCOUNT (`engine::accounts`: its `CODEX_HOME`), when there.
pub(super) fn state_dirs(
    home: &Path,
    harness: &crate::engine::harnesses::Harness,
    account: Option<&str>,
) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = harness.state.iter().map(|name| home.join(name)).collect();

    if harness.name == "codex"
        && let Some(own) = std::env::var_os("CODEX_HOME").filter(|value| !value.is_empty())
    {
        dirs.push(PathBuf::from(own));
    }

    // tests: 0 dir made in the owner's home
    for dir in dirs.iter().filter(|dir| !cfg!(test) && dir.extension().is_none()) {
        let _ = std::fs::create_dir_all(dir);
    }

    // a claude account keeps its login in the keychain: its dir is only a mark, 0 write
    let account = account.filter(|name| crate::engine::roster::valid_name(name));

    if let (Some("codex"), Some(name)) = (crate::engine::accounts::provider(harness.name), account) {
        dirs.extend(Some(crate::engine::accounts::dir("codex", name)).filter(|dir| dir.is_dir()));
    }

    dirs
}

/// The state dirs of HARNESS in SPEC's session: `state_dirs` of its login, and its space's own
/// claude dir (`accounts::claude_dir`).
pub(super) fn session_state(
    home: &Path,
    spec: &crate::engine::harness::Spec,
    harness: &crate::engine::harnesses::Harness,
) -> Vec<PathBuf> {
    let mut dirs = state_dirs(home, harness, spec.agent.account.as_deref());

    dirs.extend(crate::engine::accounts::claude_dir(spec.space, harness.name));
    dirs
}

/// What of a space's claude dir among STATE runs later or as a rule: the `.claude` part of
/// `HARNESS_PROGRAMS` in it. Its `settings.json` is the owner's copy, redone at each start.
pub(super) fn space_programs(state: &[PathBuf]) -> Vec<PathBuf> {
    let spaces = crate::engine::data_dir().join("spaces");

    state
        .iter()
        .filter(|dir| dir.starts_with(&spaces))
        .flat_map(|dir| {
            super::paths::HARNESS_PROGRAMS
                .iter()
                .filter_map(|name| name.strip_prefix(".claude/"))
                .map(|name| dir.join(name))
        })
        .collect()
}

#[cfg(test)]
#[path = "sandbox_home_tests.rs"]
mod tests;
