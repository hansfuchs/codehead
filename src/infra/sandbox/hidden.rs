//! What 0 agent reaches: the secrets under $HOME, the session variables and sockets of the
//! owner's desktop and tools.

use std::path::{Path, PathBuf};

/// Secrets under $HOME that 0 agent reads: keys, cloud logins, forge and registry tokens,
/// keyrings, browser profiles (cookies), shell histories (pasted tokens).
pub(crate) const SECRETS: [&str; 90] = [
    ".ssh",
    ".aws",
    ".config/gh",
    ".config/hub",
    ".config/glab-cli",
    ".config/gcloud",
    ".azure",
    ".kube",
    ".gnupg",
    ".password-store",
    ".config/op",
    ".docker/config.json",
    ".netrc",
    ".git-credentials",
    ".config/git/credentials",
    ".config/containers/auth.json",
    ".cargo/credentials",
    ".cargo/credentials.toml",
    ".pypirc",
    ".gem/credentials",
    ".config/tea",
    ".npmrc",
    ".yarnrc.yml",
    ".vault-token",
    ".terraform.d",
    ".config/rclone",
    ".config/doctl",
    ".config/hcloud",
    ".oci",
    ".fly",
    ".pgpass",
    ".my.cnf",
    ".local/share/keyrings",
    ".mozilla",
    ".config/google-chrome",
    ".config/chromium",
    ".config/BraveSoftware",
    ".bash_history",
    ".zsh_history",
    ".zhistory",
    ".local/share/fish/fish_history",
    ".python_history",
    // tokens of other tools: GitHub Copilot, Hugging Face, sops keys, atuin's history key, Vercel,
    // Cloudflare, npm-style configstores
    ".config/github-copilot",
    ".cache/huggingface",
    ".huggingface",
    ".config/sops",
    ".local/share/atuin",
    ".local/share/com.vercel.cli",
    ".config/vercel",
    ".wrangler",
    ".config/configstore",
    ".config/Code/User/globalStorage",
    ".config/Slack",
    ".supabase",
    ".config/.wrangler",
    ".pulumi/credentials.json",
    ".config/stripe",
    ".config/netlify",
    ".config/ngrok",
    ".doppler",
    ".cloudflared",
    ".terraformrc",
    ".sentryclirc",
    // Firefox-family browsers and app sandboxes (`app_sessions` finds profiles elsewhere too)
    ".zen",
    ".thunderbird",
    ".var/app",
    ".local/share/Steam",
    // what the owner threw away: keys and certificates too
    ".local/share/Trash",
    // file sync apps' data (MEGAsync's sockets)
    ".local/share/data",
    // editor histories (registers, pasted tokens), MCP configs with keys in their env
    ".viminfo",
    ".local/state/nvim/shada",
    ".mcp.json",
    ".config/wireguard",
    ".steam",
    // Claude Code's local control: IDE lock files (an MCP token of the editor), session keys,
    // its daemon and remote bridge
    ".claude/ide",
    ".claude/sessions",
    ".claude/daemon",
    ".claude/bridge-spawn",
    ".claude/remote",
    ".docker/run",
    // X11 and ICE cookies: with them a process types into the owner's other windows
    ".Xauthority",
    ".ICEauthority",
    // macOS: keychains, cookies, mail, messages, browser profiles
    "Library/Keychains",
    "Library/Cookies",
    "Library/Mail",
    "Library/Messages",
    "Library/Safari",
    "Library/Application Support/Google/Chrome",
    "Library/Application Support/Firefox",
    "Library/Application Support/BraveSoftware",
];

/// Env vars of the owner's session a sandboxed process never gets: its agents (ssh, gpg), its
/// buses (D-Bus starts programs outside the sandbox), its displays (keystrokes into the owner's
/// terminal), forge tokens (gh runs through the host).
pub(crate) const SESSION_ENV: [&str; 12] = [
    "SSH_AUTH_SOCK",
    "SSH_AGENT_PID",
    "GPG_AGENT_INFO",
    "DBUS_SESSION_BUS_ADDRESS",
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "XAUTHORITY",
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "GH_ENTERPRISE_TOKEN",
    "GIT_ASKPASS",
    "SSH_ASKPASS",
];

/// The sockets of the owner's session (D-Bus, systemd, ssh-agent, gpg-agent, X11, Wayland,
/// docker): hidden. Through them a process starts programs outside the sandbox. codehead's run dir
/// inside $`XDG_RUNTIME_DIR` comes back read only (the host sockets).
pub(crate) fn session_sockets() -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = ["XDG_RUNTIME_DIR"]
        .iter()
        .filter_map(std::env::var_os)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .collect();

    // X11 and ICE; docker and podman: their socket is root on the host (an owner rule
    // `read` on the socket gives it back)
    paths.extend(
        [
            "/tmp/.X11-unix",
            "/tmp/.ICE-unix",
            "/var/run/docker.sock",
            "/run/docker.sock",
            "/run/podman/podman.sock",
            // removable and mounted drives: 0 scan reaches them
            "/run/media",
            "/media",
            "/mnt",
        ]
        .map(PathBuf::from),
    );

    // an agent socket outside the runtime dir (`/tmp/ssh-XXXX/agent.123`): its dir
    if let Some(socket) = std::env::var_os("SSH_AUTH_SOCK").filter(|path| !path.is_empty()) {
        let socket = PathBuf::from(socket);

        paths.push(match socket.parent() {
            Some(dir) if dir.starts_with("/tmp") && dir != Path::new("/tmp") => dir.to_path_buf(),
            _ => socket,
        });
    }

    paths.extend(tmp_sockets(Path::new("/tmp"), 2));
    paths.extend(app_sessions());

    paths
}

/// The browser and app profiles in $HOME, `~/.config` and `~/.local/share` (2 levels deep): a dir with Chromium's
/// `Cookies` / `Local Storage` or Firefox's `cookies.sqlite` / `key4.db` / `profiles.ini` holds
/// logins (Discord, Signal, Zen, Librewolf, an editor's accounts).
fn app_sessions() -> Vec<PathBuf> {
    let home = crate::infra::config::home();

    let dirs = |dir: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect()
    };

    [home.clone(), home.join(".config"), home.join(".local/share")]
        .iter()
        .flat_map(|root| dirs(root))
        .flat_map(|app| std::iter::once(app.clone()).chain(dirs(&app)))
        .filter(|dir| is_session(dir))
        .collect()
}

/// DIR is a browser or app profile. The marks must have their kind: macOS's `~/Library` has a
/// `Cookies` dir (Safari's), 0 profile; hiding it hides every app's support files (sst's
/// pulumi in `~/Library/Application Support`).
fn is_session(dir: &Path) -> bool {
    const FILES: [&str; 4] = ["Cookies", "cookies.sqlite", "key4.db", "profiles.ini"];

    FILES.iter().any(|name| dir.join(name).is_file()) || dir.join("Local Storage").is_dir()
}

/// The owner's sockets in DIR and DEPTH levels below (a proxy of another tool, a password
/// manager's, tmux's): a socket is a file, so a sandbox without a network still reaches it.
/// codehead's own stay.
fn tmp_sockets(dir: &Path, depth: usize) -> Vec<PathBuf> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};

    // SAFETY: getuid(2) only reads the process's user id
    let uid = unsafe { libc::getuid() };
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();

    entries
        .filter(|entry| !entry.file_name().to_string_lossy().contains("codehead"))
        .flat_map(|entry| {
            let Ok(meta) = entry.metadata() else {
                return Vec::new();
            };

            match meta.file_type() {
                kind if kind.is_socket() && meta.uid() == uid => vec![entry.path()],
                kind if kind.is_dir() && depth > 0 => tmp_sockets(&entry.path(), depth - 1),
                _ => Vec::new(),
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "hidden_tests.rs"]
mod tests;
