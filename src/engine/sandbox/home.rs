//! What of the owner's $HOME a sandbox policy must find (`policy::build`): the scripts
//! the harnesses' own configs run, Codex's own home, the cache dirs the tools make.

use std::path::{Path, PathBuf};

use super::paths::{BUILT_LATER, CACHES};

/// Dirs the secret scan skips by name, anywhere: build and package trees, 0 key there.
const SCAN_SKIPS: [&str; 3] = [".git", "node_modules", "target"];

/// Dirs of $HOME the secret scan skips (besides `CACHES` and `SECRETS`): toolchains.
const HOME_SKIPS: [&str; 3] = [".cache", ".rustup", "go"];

/// Extensions of data files: a login-named file with one of these (or none) holds a login.
const DATA_EXTENSIONS: [&str; 15] = [
    "json", "yaml", "yml", "toml", "ini", "conf", "cfg", "txt", "xml", "plist", "db", "sqlite", "enc", "gpg", "asc",
];

/// How old a $HOME scan may be before a new one starts (in the background).
const SCAN_FRESH: std::time::Duration = std::time::Duration::from_secs(60);

/// What an agent reading $HOME must not reach, at any depth (big tool trees skipped): the
/// owner's sockets (a tool's server outside the sandbox: a file sync tool that uploads or writes
/// files) and key files (`*.pem`, `*.pfx`, `id_*`, `*secret*`, `credentials*`, `session`, …).
/// KEEP: what the sandbox writes (its checkouts, the harness's state): its own files stay.
pub(crate) fn home_secrets(home: &Path, keep: &[PathBuf]) -> Vec<PathBuf> {
    found_in(home)
        .into_iter()
        .filter(|path| !keep.iter().any(|kept| path.starts_with(kept)))
        .collect()
}

/// The owner's $HOME scanned in advance (a host's start) and then every `SCAN_FRESH` for the
/// host's life: a spawn waits 0, and a key saved meanwhile is hidden within a minute.
pub(crate) fn warm() {
    let home = crate::infra::config::home();

    loop {
        rescan(&home, &SCANS);
        std::thread::sleep(SCAN_FRESH);
    }
}

type Scans = Vec<(PathBuf, std::time::Instant, Vec<PathBuf>)>;

static SCANS: std::sync::Mutex<Scans> = std::sync::Mutex::new(Vec::new());

/// The last scan of HOME, unless older than 2 × `SCAN_FRESH` (0 host refreshes it: a scan now).
fn found_in(home: &Path) -> Vec<PathBuf> {
    let last = SCANS.lock().ok().and_then(|scans| {
        scans
            .iter()
            .find(|(scanned, at, _)| scanned == home && at.elapsed() < 2 * SCAN_FRESH)
            .map(|(_, _, found)| found.clone())
    });

    last.unwrap_or_else(|| rescan(home, &SCANS))
}

/// A new scan of HOME, stored in SCANS.
fn rescan(home: &Path, scans: &std::sync::Mutex<Scans>) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let skips: Vec<PathBuf> = HOME_SKIPS
        .iter()
        .chain(&CACHES)
        .chain(&crate::infra::sandbox::SECRETS)
        .map(|name| home.join(name))
        .collect();

    scan(home, &skips, &mut found);

    if let Ok(mut scans) = scans.lock() {
        scans.retain(|(scanned, ..)| scanned != home);
        scans.push((home.to_path_buf(), std::time::Instant::now(), found.clone()));
    }

    found
}

/// The owner's sockets and key-named files in DIR and below into FOUND. The entry's own type
/// (0 stat per file): a scan of a big $HOME stays in milliseconds.
fn scan(dir: &Path, skips: &[PathBuf], found: &mut Vec<PathBuf>) {
    use std::os::unix::fs::FileTypeExt;

    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let (path, Ok(kind)) = (entry.path(), entry.file_type()) else {
            continue;
        };

        // a hidden dir (SECRETS: Steam, the Trash, browser profiles) needs 0 scan inside
        let skipped = || skips.contains(&path) || SCAN_SKIPS.iter().any(|skip| path.ends_with(skip));

        if kind.is_dir() && !skipped() {
            scan(&path, skips, found);
        } else if (kind.is_socket() && own(&path)) || (kind.is_file() && secret_name(&path)) {
            found.push(path);
        }
    }
}

/// PATH belongs to this user (a socket of another user's tool: not the owner's to hide).
fn own(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;

    // SAFETY: getuid(2) only reads the process's user id
    let uid = unsafe { libc::getuid() };

    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.uid() == uid)
}

/// PATH's name says it holds a key or a login.
fn secret_name(path: &Path) -> bool {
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

/// Codex's programs in a `$CODEX_HOME` of its own (a writable state dir): its config (MCP
/// servers, `notify`), its rules (approved commands), its instructions.
pub(super) fn codex_home_programs() -> Vec<PathBuf> {
    std::env::var_os("CODEX_HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .map_or_else(Vec::new, |home| {
            ["config.toml", "rules", "AGENTS.md"]
                .map(|name| home.join(name))
                .to_vec()
        })
}

/// The cache and layer dirs of the tools HOME has (their parent dir there), made: a missing one
/// gets 0 bind, so a tool could not write its cache, or would write past its layer. 0 new dir
/// right in a shared one (`~/.cache/pre-commit`, `~/.local/share/uv`) for a tool not here.
pub(super) fn ensure_caches(home: &Path) {
    for path in CACHES.iter().chain(BUILT_LATER.iter()) {
        let Some((parent, _)) = path.rsplit_once('/') else {
            continue;
        };

        if ![".cache", ".local/share"].contains(&parent) && home.join(parent).is_dir() {
            let _ = std::fs::create_dir_all(home.join(path));
        }
    }
}

#[cfg(test)]
#[path = "sandbox_home_tests.rs"]
mod tests;
