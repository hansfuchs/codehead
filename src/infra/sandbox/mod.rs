//! The OS sandbox around each harness process (setting `sandbox = "os"`, the default):
//! bubblewrap on Linux, Seatbelt on macOS. Write: the thread's checkouts, temp, the harness's
//! state, tool caches, + what the owner's access allows. Hidden: secrets, `.env*` outside the
//! checkouts, + what the access hides. Read only: what the access says. Network: on,
//! or only through codehead's proxy (`network = "allow"`). The guard (`engine::guard`) stays as
//! the 2nd layer; the policy of a thread comes from `engine::sandbox_policy`.

mod bwrap;
pub(crate) mod container;
mod proxy;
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

/// Secrets under $HOME that 0 agent reads: keys, cloud logins, forge and registry tokens.
pub(crate) const SECRETS: [&str; 19] = [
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
    ".cargo/credentials",
    ".cargo/credentials.toml",
    ".pypirc",
    ".gem/credentials",
    ".config/tea",
];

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
    pub network: Network,
}

/// What a path of the policy becomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Rule {
    Hide,
    Write,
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
            (Rule::Read, &self.read),
            (Rule::Protect, &self.protect),
        ]
        .into_iter()
        .flat_map(|(rule, paths)| paths.iter().filter_map(move |path| Some((rule, real(path)?))))
        .collect();

        rules.sort_by_key(|(rule, path)| (path.components().count(), *rule));
        rules.dedup();
        rules
    }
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

    let bwrap = on_path("bwrap").ok_or("bwrap not installed")?;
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

/// BIN in a dir of $PATH.
pub(crate) fn on_path(bin: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;

    std::env::split_paths(&paths)
        .map(|dir| dir.join(bin))
        .find(|candidate| candidate.is_file())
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

#[cfg(test)]
#[path = "sandbox_tests.rs"]
mod tests;
