//! The OS sandbox around each harness process (setting `sandbox = "os"`, the default):
//! bubblewrap on Linux, Seatbelt on macOS. Write: the thread's checkouts, temp, the harness's
//! state, tool caches, + what the owner's access allows. Hidden: secrets, `.env*` outside the
//! checkouts, + what the access hides. Read only: what the access says. Network: on,
//! or only through codehead's proxy (`network = "allow"`). The guard (`engine::guard`) stays as
//! the 2nd layer; the policy of a thread comes from `engine::sandbox_policy`.

mod bwrap;
pub(crate) mod container;
mod proxy;
mod publish;
pub(crate) use publish::Publish;
mod seatbelt;
mod tier;

pub(crate) use proxy::{Allowlist, bridge_main, serve_tcp, serve_unix};
pub(crate) use tier::{Tier, current as tier, valid_host, valid_name};

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

/// Set inside the sandbox (`os`): the git and gh shims send remote calls to the host.
pub(crate) const MARK: &str = "CODEHEAD_SANDBOXED";

/// Port of the proxy bridge inside a Linux sandbox with 0 network (its own loopback).
pub(crate) const BRIDGE_PORT: u16 = 3128;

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
    const MARKS: [&str; 5] = ["Cookies", "Local Storage", "cookies.sqlite", "key4.db", "profiles.ini"];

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

    let session = |dir: &PathBuf| MARKS.iter().any(|name| dir.join(name).exists());

    [home.clone(), home.join(".config"), home.join(".local/share")]
        .iter()
        .flat_map(|root| dirs(root))
        .flat_map(|app| std::iter::once(app.clone()).chain(dirs(&app)))
        .filter(session)
        .collect()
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Network {
    #[default]
    On,
    /// Only through codehead's proxy, at this endpoint.
    Proxy(Endpoint),
}

/// Where the proxy listens: a Unix socket (Linux: a bridge inside the sandbox listens on
/// `BRIDGE_PORT`), or a TCP port on localhost (macOS).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Endpoint {
    Unix(PathBuf),
    Tcp(u16),
}

/// What a sandboxed process may touch. Paths that do not exist are skipped.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Policy {
    /// Read + write.
    pub write: Vec<PathBuf>,
    /// 0 read, 0 write: an empty dir or an empty file in its place.
    pub hide: Vec<PathBuf>,
    /// Read only, also inside a hidden or a write path (the owner's `read` rules).
    pub read: Vec<PathBuf>,
    /// Read only, also inside a write path (`.git/config`, `.git/hooks`).
    pub protect: Vec<PathBuf>,
    /// Written for the sandbox's life only, the owner's copy unchanged (bwrap; elsewhere: write):
    /// sources the owner's next build runs (`~/.cargo/registry/src/*/build.rs`).
    pub layered: Vec<PathBuf>,
    pub network: Network,
    /// The thread's ports reached from outside its own network (a dev server it starts).
    pub publish: Option<Publish>,
}

/// What a path of the policy becomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Rule {
    Hide,
    Write,
    Layered,
    Read,
    Protect,
}

impl Policy {
    /// The rules of the policy, parents before children (a child rule wins inside its parent):
    /// the own worktree writes inside the hidden worktrees dir, a token hides inside a cache.
    pub(crate) fn rules(&self) -> Vec<(Rule, PathBuf)> {
        let mut rules: Vec<(Rule, PathBuf)> = [
            (Rule::Hide, &self.hide),
            (Rule::Write, &self.write),
            (Rule::Layered, &self.layered),
            (Rule::Read, &self.read),
            (Rule::Protect, &self.protect),
        ]
        .into_iter()
        .flat_map(|(rule, paths)| paths.iter().filter_map(move |path| Some((rule, real(path)?))))
        .collect();

        rules.extend(pinned(&rules));
        rules.sort_by_key(|(rule, path)| (path.components().count(), *rule));
        rules.dedup();
        rules
    }
}

/// Each dir between a write path and a rule's path inside it, bound again (writable): a mount
/// point, which rename(2) refuses to move. Else `mv ~/.claude x && mkdir ~/.claude` swaps a
/// read-only `settings.json` for the agent's, `mv ~/go/pkg x` takes a layer away, `mv
/// ~/projects x` puts a fake repo where host-side git looks.
fn pinned(rules: &[(Rule, PathBuf)]) -> Vec<(Rule, PathBuf)> {
    let enclosing = |path: &Path| {
        rules
            .iter()
            .filter(|(_, other)| other != path && path.starts_with(other))
            .max_by_key(|(_, other)| other.components().count())
    };

    rules
        .iter()
        .filter_map(|(_, path)| match enclosing(path) {
            Some((Rule::Write, root)) => Some((path, root)),
            _ => None,
        })
        .flat_map(|(path, root)| {
            path.ancestors()
                .skip(1)
                .take_while(move |dir| dir != root)
                .map(|dir| (Rule::Write, dir.to_path_buf()))
        })
        .collect()
}

/// PATH with its symlinks resolved; None: 0 such path.
fn real(path: &Path) -> Option<PathBuf> {
    path.canonicalize().ok()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Backend {
    Bwrap(PathBuf),
    Seatbelt(PathBuf),
    Container(container::Container),
}

/// The sandbox state for an agent card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    /// Every harness process runs in the OS sandbox.
    Os,
    /// Every harness process runs in Docker / Podman.
    Container,
    /// The host and its harnesses run on another box (`ssh:<host>`, `provider:<name>`).
    Remote(String),
    /// `sandbox = "off"`: the setting, or the agent's file.
    Off,
    /// 0 sandbox on this machine: why.
    Missing(String),
}

impl Status {
    pub(crate) fn on(&self) -> bool {
        matches!(self, Status::Os | Status::Container | Status::Remote(_))
    }

    pub(crate) fn badge(&self) -> String {
        match self {
            Status::Os => "⛨ os".into(),
            Status::Container => "⛨ container".into(),
            Status::Remote(label) => format!("⛨ {label}"),
            Status::Off | Status::Missing(_) => "⚠ unsandboxed".into(),
        }
    }
}

static BACKEND: OnceLock<Result<Backend, String>> = OnceLock::new();

/// The sandbox of this machine, probed once. Err: why there is none.
pub(crate) fn backend() -> Result<Backend, String> {
    BACKEND.get_or_init(probe).clone()
}

/// The probe in a thread (at start: a screen never waits on it).
pub(crate) fn probe_soon() {
    std::thread::spawn(|| {
        let _ = backend();
    });
}

fn probe() -> Result<Backend, String> {
    if cfg!(target_os = "macos") {
        let path = PathBuf::from("/usr/bin/sandbox-exec");

        return path
            .is_file()
            .then_some(Backend::Seatbelt(path))
            .ok_or_else(|| "0 /usr/bin/sandbox-exec".into());
    }

    let bwrap = crate::infra::paths::which("bwrap").ok_or("bwrap not installed")?;
    let started = Command::new(&bwrap)
        .args([
            "--ro-bind",
            "/",
            "/",
            "--dev",
            "/dev",
            "--unshare-pid",
            "--proc",
            "/proc",
            "true",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());

    if started {
        Ok(Backend::Bwrap(bwrap))
    } else {
        Err("bwrap cannot start (user namespaces off?)".into())
    }
}

/// The sandbox state for the cards: the loaded settings, the probe's result. None: the probe
/// runs still (`probe_soon`).
/// UNSANDBOXED: the agent's file says `sandbox = "off"`.
pub(crate) fn status(unsandboxed: bool) -> Option<Status> {
    status_of(&tier(), unsandboxed)
}

/// `status` of TIER. A remote tier: the box's own OS sandbox wraps the harnesses (the box's
/// host checks it, this machine's probe says 0 about it).
pub(crate) fn status_of(tier: &Tier, unsandboxed: bool) -> Option<Status> {
    match tier {
        _ if unsandboxed => Some(Status::Off),
        Tier::Off => Some(Status::Off),
        Tier::Ssh(_) | Tier::Provider(_) => Some(Status::Remote(tier.label())),
        Tier::Container => Some(match container::engine() {
            Ok(_) => Status::Container,
            Err(why) => Status::Missing(why),
        }),
        Tier::Os => Some(match BACKEND.get()? {
            Ok(_) => Status::Os,
            Err(why) => Status::Missing(why.clone()),
        }),
    }
}

/// The command that runs BIN under POLICY in BACKEND, in CWD (a container's workdir). EXE:
/// codehead (the proxy bridge, the shims).
pub(crate) fn command(backend: &Backend, policy: &Policy, bin: &str, cwd: &Path, exe: &Path) -> Command {
    let mut command = match backend {
        Backend::Bwrap(path) => {
            let mut command = Command::new(path);

            command.args(bwrap::args(policy)).arg("--");

            if let Network::Proxy(Endpoint::Unix(socket)) = &policy.network {
                command
                    .arg(exe)
                    .arg("sandbox-bridge")
                    .arg(socket)
                    .arg(BRIDGE_PORT.to_string())
                    .args(policy.publish.iter().flat_map(Publish::args))
                    .arg("--");
            }

            command.arg(bin);
            command
        }
        Backend::Seatbelt(path) => {
            let mut command = Command::new(path);

            command.arg("-p").arg(seatbelt::profile(policy)).arg(bin);
            command
        }
        Backend::Container(container) => {
            let mut command = Command::new(&container.engine);

            command.args(container::args(container, policy, bin, cwd, exe));
            command
        }
    };

    // the container's own value comes with its arguments (`--env`)
    command.env(MARK, "os");

    for key in SESSION_ENV {
        command.env_remove(key);
    }

    if let Some(port) = proxy_port(&policy.network) {
        set_proxy_env(&mut command, port);
    }

    command
}

/// The localhost port a sandboxed process reaches the proxy on. None: network on.
pub(crate) fn proxy_port(network: &Network) -> Option<u16> {
    match network {
        Network::On => None,
        Network::Proxy(Endpoint::Unix(_)) => Some(BRIDGE_PORT),
        Network::Proxy(Endpoint::Tcp(port)) => Some(*port),
    }
}

fn set_proxy_env(command: &mut Command, port: u16) {
    let url = format!("http://127.0.0.1:{port}");

    for key in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
    ] {
        command.env(key, &url);
    }

    command
        .env("NO_PROXY", "localhost,127.0.0.1,::1")
        .env("no_proxy", "localhost,127.0.0.1,::1");
}

/// A sandbox proof test skips on a machine without the sandbox (WHY), unless
/// $`CODEHEAD_REQUIRE_SANDBOX` is set (CI): there a skip fails, never passes unseen.
#[cfg(test)]
pub(crate) fn skip_unsandboxed(why: &str) {
    assert!(
        std::env::var_os("CODEHEAD_REQUIRE_SANDBOX").is_none_or(|value| value.is_empty()),
        "sandbox required here: {why}"
    );
    eprintln!("skipped: {why}");
}

#[cfg(test)]
#[path = "sandbox_tests.rs"]
mod tests;
