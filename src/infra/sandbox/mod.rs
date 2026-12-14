//! The OS sandbox around each harness process (setting `sandbox = "os"`, the default):
//! bubblewrap on Linux, Seatbelt on macOS. Write: the thread's checkouts, temp, the harness's
//! state, tool caches, + what the owner's access allows. Hidden: secrets, `.env*` outside the
//! checkouts, + what the access hides. Read only: what the access says. Network: on,
//! or only through codehead's proxy (`network = "allow"`). The guard (`engine::guard`) stays as
//! the 2nd layer; the policy of a thread comes from `engine::sandbox`.

mod bwrap;
pub(crate) mod container;
pub(crate) mod docker;
mod hidden;
pub(crate) mod ssh_agent;
pub(crate) use hidden::{SECRETS, SESSION_ENV, session_sockets};
mod proxy;
mod publish;
pub(crate) use publish::Publish;
mod seatbelt;
#[cfg(target_os = "linux")]
mod seccomp;
mod tier;
mod upstream;

pub(crate) use proxy::{Allowlist, bridge_main, serve_tcp, serve_unix};
pub(crate) use tier::{Tier, current as tier, valid_host, valid_name};

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

/// Set inside the sandbox (`os`): the git and gh shims send remote calls to the host.
pub(crate) const MARK: &str = "CODEHEAD_SANDBOXED";

/// Port of the proxy bridge inside a Linux sandbox with 0 network (its own loopback).
pub(crate) const BRIDGE_PORT: u16 = 3128;

/// Port of the tools proxy's bridge (`Policy::tools`): the agent's own shell commands.
pub(crate) const TOOLS_PORT: u16 = 3129;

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
    /// The proxy of the agent's own shell commands (the harness's sandbox sends them there):
    /// `network` less the model vendors' API hosts. A harness reaches its API, a command it
    /// runs never uploads there (an API key of the attacker's, a file of the owner's).
    pub tools: Option<PathBuf>,
    /// The thread's ports reached from outside its own network (a dev server it starts).
    pub publish: Option<Publish>,
    /// codehead's Docker proxy (`docker`): the daemon's own socket stays hidden.
    pub docker: Option<docker::Docker>,
    /// codehead's SSH agent proxy (`ssh_agent`): the owner's own agent stays hidden.
    pub ssh_agent: Option<PathBuf>,
    /// Git config of the sandbox's git, command scope (`GIT_CONFIG_COUNT`): the sandbox's own
    /// hooks dir per repo (`engine::sandbox::hooks`).
    pub git_config: Vec<(String, String)>,
    /// Rules on paths by regex, after the path rules, in order (Seatbelt only; bwrap binds
    /// paths, 0 regex): Claude's scratchpads of another space's folders (`engine::sandbox::walls`).
    pub patterns: Vec<(Rule, String)>,
}

/// What a path of the policy becomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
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
        let mut rules = self.own_rules();

        rules.extend(pinned(&rules));
        rules.sort_by_key(|(rule, path)| (path.components().count(), *rule));
        rules.dedup();
        rules
    }

    /// The policy's paths with their rules, 0 pinned dir.
    fn own_rules(&self) -> Vec<(Rule, PathBuf)> {
        [
            (Rule::Hide, &self.hide),
            (Rule::Write, &self.write),
            (Rule::Layered, &self.layered),
            (Rule::Read, &self.read),
            (Rule::Protect, &self.protect),
        ]
        .into_iter()
        .flat_map(|(rule, paths)| paths.iter().filter_map(move |path| Some((rule, real(path)?))))
        .collect()
    }

    /// The dirs `pinned` binds again: each one must stay where it is.
    pub(super) fn pins(&self) -> Vec<PathBuf> {
        pinned(&self.own_rules()).into_iter().map(|(_, dir)| dir).collect()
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

/// The fds a child of COMMAND (from `command`) needs beyond its streams, for a start without
/// `pre_exec`: (fd here, its number in the child). Linux: a bwrap command's seccomp filter.
#[cfg(target_os = "linux")]
pub(crate) fn inherited(command: &Command) -> std::io::Result<Vec<(std::os::fd::OwnedFd, i32)>> {
    seccomp::inherited(command)
}

/// The command that runs BIN under POLICY in BACKEND, in CWD (a container's workdir). EXE:
/// codehead (the proxy bridge, the shims).
pub(crate) fn command(backend: &Backend, policy: &Policy, bin: &str, cwd: &Path, exe: &Path) -> Command {
    let mut command = match backend {
        Backend::Bwrap(path) => {
            let mut command = Command::new(path);

            command.args(bwrap::args(policy));

            // bwrap runs on Linux only (Seatbelt on macOS): its filter too
            #[cfg(target_os = "linux")]
            {
                command.args(["--seccomp".to_string(), seccomp::FD.to_string()]);
                seccomp::attach(&mut command);
            }

            command.arg("--");

            if let Network::Proxy(Endpoint::Unix(socket)) = &policy.network {
                command
                    .arg(exe)
                    .arg("sandbox-bridge")
                    .arg(socket)
                    .arg(BRIDGE_PORT.to_string())
                    .args(policy.publish.iter().flat_map(Publish::args))
                    .args(policy.tools.as_deref().into_iter().flat_map(tools_args))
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

    if let Some(docker) = &policy.docker {
        docker::set_env(&mut command, docker);
    }

    if let Some(socket) = &policy.ssh_agent {
        command.env("SSH_AUTH_SOCK", socket);
    }

    set_git_config(&mut command, &policy.git_config);

    command
}

/// PAIRS as git config of COMMAND's git, after the ones codehead's env has already.
pub(crate) fn set_git_config(command: &mut Command, pairs: &[(String, String)]) {
    let first = std::env::var("GIT_CONFIG_COUNT")
        .ok()
        .and_then(|count| count.parse().ok())
        .unwrap_or(0);

    command.envs(git_config_env(pairs, first));
}

/// PAIRS as git's env (`GIT_CONFIG_KEY_<n>`, `GIT_CONFIG_VALUE_<n>`, `GIT_CONFIG_COUNT`) from
/// index FIRST. 0 pair: 0 var. Never `GIT_CONFIG_PARAMETERS`: the harness's spawn sets that one
/// after this.
pub(crate) fn git_config_env(pairs: &[(String, String)], first: usize) -> Vec<(String, String)> {
    if pairs.is_empty() {
        return Vec::new();
    }

    let mut env: Vec<(String, String)> = pairs
        .iter()
        .enumerate()
        .flat_map(|(offset, (key, value))| {
            let index = first + offset;

            [
                (format!("GIT_CONFIG_KEY_{index}"), key.clone()),
                (format!("GIT_CONFIG_VALUE_{index}"), value.clone()),
            ]
        })
        .collect();

    env.push(("GIT_CONFIG_COUNT".into(), (first + pairs.len()).to_string()));
    env
}

/// The bridge's arguments of the tools proxy at SOCKET (`Policy::tools`).
fn tools_args(socket: &Path) -> [std::ffi::OsString; 3] {
    [
        "--tools".into(),
        socket.as_os_str().to_os_string(),
        TOOLS_PORT.to_string().into(),
    ]
}

/// The localhost port the agent's own shell commands reach their proxy on (`Policy::tools`),
/// else the harness's (`proxy_port`).
pub(crate) fn tools_port(policy: &Policy) -> Option<u16> {
    match (&policy.tools, &policy.network) {
        (Some(_), Network::Proxy(Endpoint::Unix(_))) => Some(TOOLS_PORT),
        _ => proxy_port(&policy.network),
    }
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

    // node's own `fetch` reads the proxy env only with it
    command
        .env("NODE_USE_ENV_PROXY", "1")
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

    // a check run of codehead's ledger names the skip (`checks::run::SKIPS_ENV`)
    if let Some(file) = std::env::var_os("CODEHEAD_SKIPS") {
        use std::io::Write;

        let line = format!("{}\n", why.replace('\n', " "));
        let appended = std::fs::OpenOptions::new().create(true).append(true).open(file);
        let _ = appended.and_then(|mut file| file.write_all(line.as_bytes()));
    }
}

/// A test that needs WHAT skips inside a macOS sandbox (an agent's check run), which forbids
/// it: a sandbox of its own, loopback sockets, a pty, the process list. True: skipped.
#[cfg(test)]
pub(crate) fn skip_nested(what: &str) -> bool {
    static NESTED: OnceLock<bool> = OnceLock::new();

    // asked of the OS, not of `MARK`: `.cargo/config.toml` empties it for every test. A
    // sandboxed process may not start a sandbox of its own
    let nested = *NESTED.get_or_init(|| {
        Command::new("/usr/bin/sandbox-exec")
            .args(["-p", "(version 1)(allow default)", "/usr/bin/true"])
            .output()
            .is_ok_and(|output| String::from_utf8_lossy(&output.stderr).contains("sandbox_apply:"))
    });

    if nested {
        skip_unsandboxed(&format!("{what}: 0 inside a sandbox"));
    }

    nested
}

#[cfg(test)]
#[path = "sandbox_tests.rs"]
mod tests;
