//! The sandbox policy of 1 harness process: what the agent of a thread may write, what it never
//! reads, how it reaches the network. The owner's access of the thread
//! (`domain::sandbox_access`) sets what lies outside its checkouts; secrets stay hidden and
//! codehead's own files read only in every template. The mechanism: `infra::sandbox`.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use super::sandbox_paths::{
    AUTOSTART, BUILT_LATER, CACHES, HARNESS_CREDENTIALS, HARNESS_PROGRAMS, JUDGED, PROGRAMS, RUNS_LATER,
};
use crate::domain::sandbox_access::{Access, Level, Template};
use crate::infra::sandbox::{Backend, Network, Policy, Tier};

pub(crate) use super::sandbox_git::git_dirs;
use super::sandbox_git::{ensure_guarded, git_guard, is_shared, submodule_guards};
use super::sandbox_home::{claude_scripts, codex_home_programs, ensure_caches};
pub(crate) use super::sandbox_network::open_proxy_port;
use super::sandbox_network::{network, published};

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
    /// The owner's session sockets and codehead's keys (`engine::auth`): hidden.
    pub session: Vec<PathBuf>,
    /// codehead's run dir (the host sockets): read only, also inside a hidden session dir.
    pub run: Vec<PathBuf>,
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

    let mut hide = hidden(inputs);

    let mut protect = under_home(&PROGRAMS);

    protect.extend(under_home(&HARNESS_PROGRAMS));
    protect.extend(codex_home_programs());
    protect.extend(claude_scripts(&home.join(".claude/settings.json"), home));

    protect.extend(inputs.codehead.iter().cloned());

    // the git dirs' programs (config, hooks), and what names a git dir: a `.git` file or a
    // `commondir` that points elsewhere gives host-side git another config
    protect.extend(repo_guards(inputs));

    match template {
        Template::Open => {
            let others = others(inputs);
            let repos: Vec<PathBuf> = own_repos(inputs).into_iter().chain(others.iter().cloned()).collect();

            // $HOME, and every known repo wherever it lies (/srv, /mnt …): the main checkout
            // of the thread's worktree too
            write.extend([home.clone(), inputs.worktrees.clone()]);
            write.extend(repos.iter().cloned());
            protect.extend(under_home(&AUTOSTART));
            protect.extend(others.iter().flat_map(|repo| git_guard(repo)));
            protect.extend(repos.iter().flat_map(|repo| RUNS_LATER.map(|name| repo.join(name))));
        }
        Template::Read => {}
        Template::Private => {
            hide.push(inputs.worktrees.clone());
            hide.extend(others(inputs));
        }
    }

    let mut read = inputs.run.clone();

    if let Network::Proxy(crate::infra::sandbox::Endpoint::Unix(socket)) = &inputs.network {
        read.push(socket.clone());
    }

    let mut policy = Policy {
        write,
        hide,
        read,
        protect,
        layered: under_home(&BUILT_LATER),
        network: inputs.network.clone(),
        publish: None,
    };

    apply_rules(&inputs.access, &mut policy);

    policy
}

/// What INPUTS' sandbox never reads: secrets, `.env` files, the owner's session sockets, its
/// sockets and key files anywhere in $HOME (never the sandbox's own), other harnesses' logins,
/// other threads' proxies and published ports.
fn hidden(inputs: &Inputs) -> Vec<PathBuf> {
    let home = &inputs.home;
    let mut hide: Vec<PathBuf> = crate::infra::sandbox::SECRETS
        .iter()
        .map(|name| home.join(name))
        .collect();

    // the sandbox's own checkouts and state only: another thread's worktree `.env` hides too
    let keep: Vec<PathBuf> = inputs.checkouts.iter().chain(&inputs.state).cloned().collect();

    hide.extend(env_files(inputs));
    hide.extend(inputs.session.iter().cloned());
    hide.extend(super::sandbox_home::home_secrets(home, &keep));
    hide.extend(
        HARNESS_CREDENTIALS
            .iter()
            .map(|name| home.join(name))
            .filter(|login| !inputs.state.iter().any(|state| login.starts_with(state))),
    );

    hide.extend(
        inputs.run.iter().flat_map(|run| {
            [super::sandbox_network::PROXIES, super::sandbox_network::PORTS].map(|name| run.join(name))
        }),
    );

    hide
}

/// What in the checkouts and their git dirs runs a program or names a rule outside the
/// sandbox: read only.
fn repo_guards(inputs: &Inputs) -> Vec<PathBuf> {
    let mut protect = Vec::new();

    // `codehead-hooks`, `codehead-branch`: a worktree's hooks dir and pinned branch
    // (`infra::branch_pin`); `worktrees`: the other
    // threads' git dirs in a shared one (the own one is a write path: it wins inside)
    for dir in &inputs.git_dirs {
        protect.extend(
            [
                "config",
                "config.worktree",
                "hooks",
                "codehead-hooks",
                "codehead-branch",
                "commondir",
                "gitdir",
                "worktrees",
            ]
            .map(|name| dir.join(name)),
        );
        protect.extend(submodule_guards(dir));
    }

    let shared: Vec<&PathBuf> = inputs.git_dirs.iter().filter(|dir| is_shared(dir)).collect();
    let main_checkout = inputs.checkouts.iter().any(|checkout| checkout.join(".git").is_dir());

    for common in shared {
        // remote-tracking refs: the Changes view, the checks and a new thread's base read
        // `origin/*` (fetch, pull and push run in the host: the agent never writes them)
        protect.extend([common.join("refs/remotes"), common.join(super::sandbox_git::ALTERNATES)]);

        // the hooks dir host-side git runs: a `core.hooksPath` may name one in a written place
        // (`.husky` of the main checkout under `open`, `~/.githooks`)
        protect.extend(hooks_dirs(&inputs.checkouts, common));

        // 0 checkout is the main one: the shared git dir's HEAD is the owner's (its branch)
        if !main_checkout {
            protect.push(common.join("HEAD"));
        }
    }

    // the rules the agent is judged by: its checks, benches, flows (`thread checks` / `bench`
    // write them through the host, never the agent itself)
    for checkout in &inputs.checkouts {
        // a worktree's `.git` file (a dir: the main checkout's own git dir, written by git)
        if checkout.join(".git").is_file() {
            protect.push(checkout.join(".git"));
        }

        // the dir too: a renamed `.codehead` would leave its read-only files behind
        protect.push(checkout.join(".codehead"));
        protect.extend(JUDGED.map(|name| checkout.join(".codehead").join(name)));
        protect.extend(RUNS_LATER.map(|name| checkout.join(name)));
    }

    protect
}

/// The hooks dir host-side git runs for each of CHECKOUTS (COMMON: the shared git dir), and its
/// parent when that lies in a checkout: husky's `.husky/_` runs `.husky/<hook>`.
fn hooks_dirs(checkouts: &[PathBuf], common: &Path) -> Vec<PathBuf> {
    let inside = |dir: &Path| {
        checkouts
            .iter()
            .any(|checkout| dir.starts_with(checkout) && dir != checkout)
    };

    let hooks: Vec<PathBuf> = checkouts
        .iter()
        .map(|checkout| crate::infra::branch_pin::repo_hooks(checkout, common))
        .collect();
    let parents: Vec<PathBuf> = hooks
        .iter()
        .filter_map(|dir| dir.parent())
        .filter(|parent| inside(parent))
        .map(Path::to_path_buf)
        .collect();

    hooks.into_iter().chain(parents).collect()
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

/// The hidden session paths and the read-only run dir of a sandbox (`Inputs::session`, `run`).
fn session_paths() -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut session = crate::infra::sandbox::session_sockets();

    if let Ok(keys) = super::auth::ensure_keys_dir() {
        session.push(keys);
    }

    // the scratch dirs: another thread's side-job answer, a check's report
    session.push(super::run_dir().join(crate::infra::paths::SCRATCH));

    (session, vec![super::run_dir()])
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
    let git_dirs: Vec<PathBuf> = checkouts.iter().flat_map(|dir| git_dirs(dir)).collect();

    ensure_guarded(&git_dirs, &checkouts);

    ensure_caches(&home);

    let (session, run) = session_paths();
    let state = state_dirs(&home, harness);
    let network = network(&backend, spec.thread, &settings);
    let repo = thread.as_ref().and_then(crate::domain::threads::repo_of_thread_store);

    // a thread and its sub-threads share 1 port block: 1 ports dir per family
    let block = thread
        .as_ref()
        .and_then(|thread| Some((thread.of.clone().unwrap_or_else(|| thread.id.clone()), thread.port?)));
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
        session,
        run,
    };

    let mut policy = build(&inputs);

    policy.publish = block.and_then(|(family, first)| published(&backend, &family, first, &policy.network));
    policy
        .write
        .extend(policy.publish.iter().map(|publish| publish.dir.clone()));

    Some((backend, policy))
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

/// The sandbox of the checks codehead runs in DIR (the ledger, the benches): writes in WRITES
/// (DIR; a bench: its 2 sides and its output dir), temp and caches, reads the rest (template
/// `read`, the owner's rules on top); secrets hidden; the network of the agents (a test run
/// fetches; strict: through the proxy). Their git (a `.git` dir or file, the shared git dir)
/// stays read only: a check is the agent's code, a moved ref or a hook there would reach the
/// owner's next git call. Ok(None): off. Err: on, but 0 OS sandbox here (the agent wrote the
/// checks: they never run unsandboxed).
pub(crate) fn for_checks(dir: &Path, writes: &[PathBuf]) -> Result<Option<(Backend, Policy)>, String> {
    read_only(dir, writes, Vec::new())
}

/// The sandbox of a side job (a review, a commit message) of HARNESS in DIR: the checks' with 0
/// write in DIR (WRITES only: its answer file), the harness's state written. The agent wrote
/// DIR: a project plugin or hook there (`.opencode/plugin`, `opencode.json`) runs when the
/// harness starts.
pub(crate) fn for_side_job(
    dir: &Path,
    harness: &crate::engine::harnesses::Harness,
    writes: &[PathBuf],
) -> Result<Option<(Backend, Policy)>, String> {
    read_only(dir, writes, state_dirs(&crate::infra::config::home(), harness))
}

/// The `read` template in DIR: writes in WRITES and STATE, temp and caches (`for_checks`).
fn read_only(dir: &Path, writes: &[PathBuf], state: Vec<PathBuf>) -> Result<Option<(Backend, Policy)>, String> {
    let settings = crate::infra::config::sandbox();

    if settings.tier == "off" {
        return Ok(None);
    }

    // tests: the checks' own logic, also where bwrap is there but cannot start (inside another
    // sandbox); the sandbox proofs run on their own (`sandbox_policy_tests`)
    if cfg!(test) {
        return Ok(None);
    }

    let backend = crate::infra::sandbox::backend()?;

    let network = network(&backend, "checks", &settings);
    let (session, run) = session_paths();
    let inputs = Inputs {
        home: crate::infra::config::home(),
        git_dirs: Vec::new(),
        checkouts: writes.to_vec(),
        state,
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
        network,
        session,
        run,
    };
    let mut policy = build(&inputs);

    policy
        .protect
        .extend(writes.iter().map(|checkout| checkout.join(".git")));

    Ok(Some((backend, policy)))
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

/// The path a tool OUTPUT says the sandbox refused (`/x: Read-only file system`, `cannot
/// open '/x': Permission denied`). None: 0 such refusal.
pub(crate) fn blocked_path(output: &str) -> Option<String> {
    static PATTERN: OnceLock<regex::Regex> = OnceLock::new();

    let pattern = PATTERN.get_or_init(|| {
        regex::Regex::new(
            r"'?((?:/|~/)[^\s:'\x22]+)'?: (?:Read-only file system|Permission denied|Operation not permitted)",
        )
        .expect("valid pattern")
    });

    pattern.captures(output).map(|found| found[1].to_string())
}

#[cfg(test)]
#[path = "sandbox_policy_tests.rs"]
mod tests;
