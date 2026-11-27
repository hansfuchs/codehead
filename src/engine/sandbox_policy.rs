//! The sandbox policy of 1 harness process: what the agent of a thread may write, what it never
//! reads, how it reaches the network. The owner's access of the thread
//! (`domain::sandbox_access`) sets what lies outside its checkouts; secrets stay hidden and
//! codehead's own files read only in every template. The mechanism: `infra::sandbox`.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::domain::sandbox_access::{Access, Level, Template};
use crate::infra::sandbox::{Allowlist, Backend, Endpoint, Network, Policy, Tier};

/// Tool caches and stores under $HOME: builds and installs write there.
const CACHES: [&str; 16] = [
    ".cache",
    ".cargo",
    ".npm",
    ".bun",
    ".yarn",
    ".pnpm-store",
    ".local/share/pnpm",
    ".local/share/uv",
    ".local/share/mise",
    ".local/state",
    ".gradle",
    ".m2",
    "go",
    ".deno",
    ".nuget",
    ".pub-cache",
];

/// Programs and configs inside the caches: read only (an agent that swaps `~/.cargo/bin/cargo`
/// runs as the owner the next time).
const PROGRAMS: [&str; 8] = [
    ".cargo/bin",
    ".cargo/env",
    ".cargo/config.toml",
    ".cargo/config",
    ".bun/bin",
    "go/bin",
    ".local/share/pnpm/global",
    ".local/share/mise/shims",
];

/// Files under $HOME that run as the owner later (shells, logins, git): read only with
/// `open` (an agent that writes `~/.bashrc` runs at the owner's next shell).
const AUTOSTART: [&str; 14] = [
    ".bashrc",
    ".bash_profile",
    ".bash_login",
    ".profile",
    ".zshrc",
    ".zshenv",
    ".zprofile",
    ".zlogin",
    ".config/fish",
    ".config/autostart",
    ".config/systemd",
    ".config/environment.d",
    ".gitconfig",
    ".config/git",
];

/// The harnesses' own API hosts: `network = "allow"` lets them through always.
const HARNESS_HOSTS: [&str; 18] = [
    ".anthropic.com",
    ".claude.ai",
    ".claude.com",
    ".openai.com",
    ".chatgpt.com",
    ".opencode.ai",
    ".cursor.com",
    ".cursor.sh",
    ".x.ai",
    ".moonshot.ai",
    ".moonshot.cn",
    ".kimi.com",
    ".ampcode.com",
    ".sourcegraph.com",
    ".devin.ai",
    ".openrouter.ai",
    ".nousresearch.com",
    ".googleapis.com",
];

/// What the policy of a thread's harness is built from.
#[derive(Clone, Debug, Default)]
pub(crate) struct Inputs {
    pub home: PathBuf,
    /// The thread's checkouts: the work dir first.
    pub checkouts: Vec<PathBuf>,
    /// The checkouts' git dirs: the shared one (`.git`) and the worktree's own.
    pub git_dirs: Vec<PathBuf>,
    /// The harness's state under $HOME (`Harness::state`).
    pub state: Vec<PathBuf>,
    /// Repos of other threads and of the home repo's list.
    pub others: Vec<PathBuf>,
    /// codehead's worktrees dir: every thread's worktree.
    pub worktrees: PathBuf,
    /// codehead's own files (settings, agents, thread records): read only, so 0 agent changes
    /// its own access.
    pub codehead: Vec<PathBuf>,
    /// The owner's access of the thread (`sandbox_access::effective`).
    pub access: Access,
    pub network: Network,
}

/// The policy of INPUTS.
pub(crate) fn build(inputs: &Inputs) -> Policy {
    let home = &inputs.home;
    let under_home = |names: &[&str]| -> Vec<PathBuf> { names.iter().map(|name| home.join(name)).collect() };
    let template = inputs.access.template();

    let mut write = inputs.checkouts.clone();

    write.extend(inputs.git_dirs.iter().cloned());
    write.extend(temp_dirs());
    write.extend(inputs.state.iter().cloned());
    write.extend(under_home(&CACHES));

    let mut hide = under_home(&crate::infra::sandbox::SECRETS);

    hide.extend(env_files(inputs));

    let mut protect = under_home(&PROGRAMS);

    protect.extend(inputs.codehead.iter().cloned());

    for dir in &inputs.git_dirs {
        protect.extend(["config", "config.worktree", "hooks"].map(|name| dir.join(name)));
    }

    match template {
        Template::Open => {
            let others = others(inputs);

            // $HOME, and every known repo wherever it lies (/srv, /mnt …): the main checkout
            // of the thread's worktree too
            write.extend([home.clone(), inputs.worktrees.clone()]);
            write.extend(own_repos(inputs));
            write.extend(others.iter().cloned());
            protect.extend(under_home(&AUTOSTART));
            protect.extend(others.iter().flat_map(|repo| git_guard(repo)));
        }
        Template::Read => {}
        Template::Private => {
            hide.push(inputs.worktrees.clone());
            hide.extend(others(inputs));
        }
    }

    let mut policy = Policy {
        write,
        hide,
        read: Vec::new(),
        protect,
        network: inputs.network.clone(),
    };

    apply_rules(&inputs.access, &mut policy);

    policy
}

/// The owner's rules of ACCESS on top of POLICY: a rule's path leaves the lists it is in, then
/// gets its level (its children's rules stay: a key inside a written repo stays hidden).
fn apply_rules(access: &Access, policy: &mut Policy) {
    for rule in &access.rules {
        let same = |path: &PathBuf| path == &rule.path || (real(path).is_some() && real(path) == real(&rule.path));

        for list in [
            &mut policy.write,
            &mut policy.hide,
            &mut policy.read,
            &mut policy.protect,
        ] {
            list.retain(|path| !same(path));
        }

        match rule.level {
            Level::Write => {
                policy.write.push(rule.path.clone());
                policy.protect.extend(git_guard(&rule.path));
            }
            Level::Read => policy.read.push(rule.path.clone()),
            Level::Hidden => policy.hide.push(rule.path.clone()),
        }
    }
}

/// The git config and hooks of the repo at DIR: read only (a hook runs at the owner's next git
/// call, outside the sandbox).
fn git_guard(dir: &Path) -> Vec<PathBuf> {
    let git = dir.join(".git");

    if !git.is_dir() {
        return Vec::new();
    }

    ["config", "hooks"].map(|name| git.join(name)).to_vec()
}

/// codehead's own files: the settings, the agents, flows, thread records, the shims.
pub(crate) fn codehead_files() -> Vec<PathBuf> {
    let mut files = vec![
        crate::infra::config::path(),
        super::config_dir(),
        super::shared_dir(),
        super::data_dir(),
    ];

    files.dedup();
    files
}

fn temp_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![std::env::temp_dir(), PathBuf::from("/tmp"), PathBuf::from("/var/tmp")];

    dirs.dedup();
    dirs
}

/// The main checkouts of the thread's checkouts (a linked worktree: its repo's).
fn own_repos(inputs: &Inputs) -> Vec<PathBuf> {
    inputs
        .checkouts
        .iter()
        .filter_map(|dir| crate::domain::threads::repo_root(dir))
        .collect()
}

/// The other repos: 0 checkout's own repo, 0 repo that holds a checkout (or is held by one).
fn others(inputs: &Inputs) -> Vec<PathBuf> {
    let own: Vec<PathBuf> = inputs
        .checkouts
        .iter()
        .flat_map(|dir| [Some(dir.clone()), crate::domain::threads::repo_root(dir)])
        .flatten()
        .filter_map(|dir| real(dir.as_path()))
        .collect();

    inputs
        .others
        .iter()
        .filter_map(|repo| real(repo))
        .filter(|repo| !own.iter().any(|dir| dir.starts_with(repo) || repo.starts_with(dir)))
        .collect()
}

fn real(path: &Path) -> Option<PathBuf> {
    path.canonicalize().ok()
}

/// `.env*` files outside the checkouts: in the main checkouts of their repos (3 levels deep)
/// and in $HOME.
fn env_files(inputs: &Inputs) -> Vec<PathBuf> {
    let own: Vec<PathBuf> = inputs.checkouts.iter().filter_map(|dir| real(dir)).collect();
    let mut roots: Vec<PathBuf> = inputs
        .checkouts
        .iter()
        .filter_map(|dir| crate::domain::threads::repo_root(dir))
        .filter_map(|root| real(root.as_path()))
        .filter(|root| !own.contains(root))
        .collect();

    roots.dedup();

    let mut found = Vec::new();

    for root in &roots {
        scan_env_files(root, 3, &mut found);
    }

    scan_env_files(&inputs.home, 0, &mut found);

    found
}

/// `.env*` files in DIR and DEPTH levels below it (0 `.git`, `node_modules`, `target`).
fn scan_env_files(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(kind) = entry.file_type() else { continue };

        if kind.is_file() && name.starts_with(".env") {
            found.push(entry.path());
        } else if kind.is_dir() && depth > 0 && !matches!(name.as_str(), ".git" | "node_modules" | "target") {
            scan_env_files(&entry.path(), depth - 1, found);
        }
    }
}

/// The git dirs of the checkout DIR: the shared one and its own (a worktree's).
pub(crate) fn git_dirs(dir: &Path) -> Vec<PathBuf> {
    let Some(git) = crate::infra::pushlock::real_git() else {
        return Vec::new();
    };

    let out = std::process::Command::new(git)
        .current_dir(dir)
        .args([
            "rev-parse",
            "--path-format=absolute",
            "--git-common-dir",
            "--absolute-git-dir",
        ])
        .stderr(std::process::Stdio::null())
        .output();

    let Some(out) = out.ok().filter(|out| out.status.success()) else {
        return Vec::new();
    };

    let mut dirs: Vec<PathBuf> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(PathBuf::from)
        .collect();

    dirs.dedup();

    dirs
}

/// The repos of the other threads and of the home repo's list, outside thread THREAD (the home
/// repo itself stays: every agent reads its AGENTS.md).
pub(crate) fn other_repos(thread: &str) -> Vec<PathBuf> {
    let home_repo = crate::infra::config::home_repo().and_then(|path| real(&path));
    let mut repos: Vec<PathBuf> = crate::infra::home::repos().into_iter().map(|repo| repo.path).collect();

    for other in super::store::all().into_iter().filter(|other| other.id != thread) {
        repos.extend(crate::domain::threads::repo_root(Path::new(&other.dir)));
    }

    repos.sort();
    repos.dedup();
    repos.retain(|repo| real(repo).is_some() && real(repo) != home_repo);

    repos
}

/// The sandbox of SPEC's harness HARNESS: None when off or 0 sandbox on this machine (the card
/// says so).
pub(crate) fn of(
    spec: &super::harness::Spec,
    harness: &crate::engine::harnesses::Harness,
) -> Option<(Backend, Policy)> {
    let settings = crate::infra::config::sandbox();
    let thread = super::store::load(spec.thread);
    let tier = super::remote::tier_of(thread.as_ref());

    if tier == Tier::Off || spec.agent.sandbox.as_deref() == Some("off") {
        return None;
    }

    let backend = match tier {
        Tier::Container => Backend::Container(container_of(spec.dir, thread.as_ref())?),
        _ => crate::infra::sandbox::backend().ok()?,
    };

    let home = crate::infra::config::home();
    let mut checkouts = vec![spec.dir.to_path_buf()];

    checkouts.extend(spec.extra.iter().cloned());
    let git_dirs = checkouts.iter().flat_map(|dir| git_dirs(dir)).collect();
    let state = state_dirs(&home, harness);
    let network = network(&backend, spec.thread, &settings);
    let repo = thread.as_ref().and_then(crate::domain::threads::repo_of_thread_store);
    let own = thread.map_or_default(|thread| thread.access);
    let inputs = Inputs {
        home,
        checkouts,
        git_dirs,
        state,
        others: other_repos(spec.thread),
        worktrees: super::data_dir().join("worktrees"),
        codehead: codehead_files(),
        access: crate::domain::sandbox_access::effective(
            &crate::domain::sandbox_access::defaults_in(&settings, repo.as_deref()),
            &own,
        ),
        network,
    };

    Some((backend, build(&inputs)))
}

/// The container of a harness in the checkout DIR of THREAD: its setup snapshot, else the
/// repo's devcontainer image (a Dockerfile: built now when the setup did not), else the
/// `container_image` setting. None: 0 docker / podman, or the build failed (the card says so).
fn container_of(
    dir: &Path,
    thread: Option<&super::store::Thread>,
) -> Option<crate::infra::sandbox::container::Container> {
    use crate::infra::sandbox::container;

    let engine = container::engine().ok()?;
    let source = container::source(dir, &crate::infra::config::container_image());
    let snapshot = thread.and_then(|thread| thread.setup_image.as_deref());
    let image =
        container::image_now(&engine, &source, snapshot).or_else(|| container::prepare(&engine, &source).ok())?;

    Some(container::Container { engine, image })
}

/// The sandbox of the checks codehead runs in DIR (the ledger): writes in DIR, its git dirs,
/// temp and caches, reads the rest (template `read`, the owner's rules on top); secrets
/// hidden; network on (a test run fetches). None: off.
pub(crate) fn for_checks(dir: &Path) -> Option<(Backend, Policy)> {
    let settings = crate::infra::config::sandbox();

    if settings.tier == "off" {
        return None;
    }

    let backend = crate::infra::sandbox::backend().ok()?;
    let checkouts = vec![dir.to_path_buf()];
    let inputs = Inputs {
        home: crate::infra::config::home(),
        git_dirs: git_dirs(dir),
        checkouts,
        state: Vec::new(),
        others: Vec::new(),
        worktrees: super::data_dir().join("worktrees"),
        codehead: codehead_files(),
        access: crate::domain::sandbox_access::effective(
            &crate::domain::sandbox_access::defaults_in(&settings, crate::domain::threads::repo_root(dir).as_deref()),
            &Access {
                template: Some(Template::Read),
                rules: Vec::new(),
            },
        ),
        network: Network::On,
    };

    Some((backend, build(&inputs)))
}

/// HARNESS's state dirs under HOME, made when missing (a file: only when there).
fn state_dirs(home: &Path, harness: &crate::engine::harnesses::Harness) -> Vec<PathBuf> {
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

    dirs
}

/// The network of a sandbox: on, or (`network = "allow"`) the proxy of this host, started once.
fn network(backend: &Backend, thread: &str, settings: &crate::infra::config::Sandbox) -> Network {
    if !settings.strict {
        return Network::On;
    }

    let allow = Allowlist::new(
        settings
            .allow
            .iter()
            .cloned()
            .chain(HARNESS_HOSTS.iter().map(|host| (*host).to_string())),
    );

    match backend {
        Backend::Bwrap(_) => {
            let socket = super::run_dir().join(format!("{thread}.proxy"));

            started(&format!("unix:{}", socket.display()), || {
                crate::infra::sandbox::serve_unix(&socket, allow.clone()).map(|()| Endpoint::Unix(socket.clone()))
            })
        }
        Backend::Seatbelt(_) | Backend::Container(_) => started("tcp", || {
            crate::infra::sandbox::serve_tcp(allow.clone()).map(Endpoint::Tcp)
        }),
    }
    .map_or(Network::On, Network::Proxy)
}

/// A proxy of this process with an allow-all list on localhost: Claude Code's own sandbox
/// sends its traffic there with `network = "on"`.
pub(crate) fn open_proxy_port() -> Option<u16> {
    match started("open", || {
        crate::infra::sandbox::serve_tcp(Allowlist::default()).map(Endpoint::Tcp)
    }) {
        Some(Endpoint::Tcp(port)) => Some(port),
        _ => None,
    }
}

/// The endpoint of the proxy KEY of this process: START runs once per key.
fn started(key: &str, start: impl FnOnce() -> std::io::Result<Endpoint>) -> Option<Endpoint> {
    static PROXIES: OnceLock<Mutex<Vec<(String, Endpoint)>>> = OnceLock::new();
    let mut proxies = PROXIES.get_or_init(Mutex::default).lock().ok()?;

    if let Some((_, endpoint)) = proxies.iter().find(|(name, _)| name == key) {
        return Some(endpoint.clone());
    }

    let endpoint = start().ok()?;

    proxies.push((key.to_string(), endpoint.clone()));

    Some(endpoint)
}

/// Codex's own sandbox for AGENT; CONFINED: in codehead's OS sandbox. Off only with
/// `sandbox = "off"` (the setting or the agent's file), or inside Seatbelt (macOS refuses a
/// sandbox inside a sandbox).
pub(crate) fn codex_sandbox(agent: &crate::engine::roster::Agent, confined: bool) -> &'static str {
    let nested_refused = confined && matches!(crate::infra::sandbox::backend(), Ok(Backend::Seatbelt(_)));
    let off = crate::infra::config::sandbox().tier == "off" || agent.sandbox.as_deref() == Some("off");

    if agent.mode == "plan" {
        "read-only"
    } else if off || nested_refused {
        "danger-full-access"
    } else {
        "workspace-write"
    }
}

/// Codex's `sandbox_workspace_write`: the cwd and EXTRA checkouts, the git dirs, caches
/// (POLICY's write paths, when confined), network on (codehead's sandbox sets the network).
pub(crate) fn codex_workspace(policy: Option<&Policy>, extra: &[PathBuf]) -> serde_json::Value {
    let roots: Vec<String> = policy
        .map_or(extra, |policy| policy.write.as_slice())
        .iter()
        .filter(|path| path.exists())
        .map(|path| path.display().to_string())
        .collect();

    serde_json::json!({"writable_roots": roots, "network_access": true})
}

/// Claude Code's own sandbox (`--settings`) inside POLICY: on with `failIfUnavailable` where
/// it can start (Linux: bwrap + socat; macOS refuses a sandbox inside Seatbelt). Its traffic
/// goes to codehead's proxy, its Bash may reach the host socket (the git and gh shims).
pub(crate) fn claude_sandbox(policy: &Policy) -> Option<serde_json::Value> {
    let bwrap = matches!(crate::infra::sandbox::backend(), Ok(Backend::Bwrap(_)));

    if !bwrap || crate::infra::sandbox::on_path("socat").is_none() {
        return None;
    }

    let port = crate::infra::sandbox::proxy_port(&policy.network).or_else(open_proxy_port)?;

    Some(claude_settings(policy, port))
}

/// Claude Code's `--settings` of its own sandbox in POLICY, its traffic to the proxy at PORT.
pub(crate) fn claude_settings(policy: &Policy, port: u16) -> serde_json::Value {
    let paths = |list: &[PathBuf]| -> Vec<String> {
        list.iter()
            .filter(|path| path.exists())
            .map(|path| path.display().to_string())
            .collect()
    };

    serde_json::json!({"sandbox": {
        "enabled": true,
        "failIfUnavailable": true,
        "autoAllowBashIfSandboxed": true,
        "filesystem": {
            "allowWrite": paths(&policy.write),
            "denyRead": paths(&policy.hide),
            "denyWrite": paths(&[policy.protect.as_slice(), policy.read.as_slice()].concat()),
            "allowRead": paths(&[policy.read.as_slice(), &[super::run_dir()]].concat()),
        },
        "network": {"httpProxyPort": port, "allowAllUnixSockets": true},
    }})
}

#[cfg(test)]
#[path = "sandbox_policy_tests.rs"]
mod tests;
