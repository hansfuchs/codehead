//! The sandbox policy of 1 harness process: what the agent of a thread may write, what it never
//! reads, how it reaches the network. The owner's access of the thread
//! (`domain::sandbox_access`) sets what lies outside its checkouts; secrets stay hidden and
//! codehead's own files read only in every template. The mechanism: `infra::sandbox`.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use super::paths::{
    AUTOSTART, BUILT_LATER, CACHES, HARNESS_CREDENTIALS, HARNESS_PROGRAMS, JUDGED, PROGRAMS, is_home, runs_later,
};
use crate::domain::sandbox_access::{Access, Level, Template};
use crate::infra::sandbox::{Backend, Network, Policy, Tier};

use super::git::git_dirs;
use super::git::{ensure_guarded, git_guard, is_shared, submodule_guards};
use super::home::{claude_scripts, codex_home_programs, ensure_caches};
use super::network::{network, published};
use super::worktrees::Linked;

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
    /// The linked worktrees of the checkouts' repos: write access to a repo covers them
    /// (`worktrees`). None: they stay out of reach (a check, a hook, a side job).
    pub linked: Option<Vec<Linked>>,
    /// codehead's own files (settings, agents, thread records): read only, so 0 agent changes
    /// its own access.
    pub codehead: Vec<PathBuf>,
    /// The owner's access of the thread (`sandbox_access::effective`).
    pub access: Access,
    pub network: Network,
    /// The tools proxy's socket (`Policy::tools`).
    pub tools: Option<PathBuf>,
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

    if let Some(peers) = peers(inputs) {
        let reach = repo_worktrees(inputs, &peers);

        write.extend(reach.write);
        protect.extend(reach.protect);
    }

    match template {
        Template::Open => {
            let others = others(inputs);
            let repos: Vec<PathBuf> = own_repos(inputs).into_iter().chain(others.iter().cloned()).collect();

            // $HOME, and every known repo wherever it lies (/srv, /mnt …): the main checkout
            // of the thread's worktree too
            write.extend([home.clone(), inputs.worktrees.clone()]);
            write.extend(repos.iter().cloned());
            protect.extend(home_guards(inputs));
            protect.extend(own_repos(inputs).iter().flat_map(|repo| runs_later(repo, home)));
        }
        Template::Read => {}
        Template::Private => {
            hide.push(inputs.worktrees.clone());
            hide.extend(others(inputs));
        }
    }

    // a thread in $HOME writes all of it in every template: guarded as `open` guards $HOME
    if home_thread(inputs) {
        protect.extend(home_guards(inputs));
    }

    let mut read = inputs.run.clone();

    if let Network::Proxy(crate::infra::sandbox::Endpoint::Unix(socket)) = &inputs.network {
        read.push(socket.clone());
    }

    read.extend(inputs.tools.iter().cloned());

    let mut policy = Policy {
        write,
        hide,
        read,
        protect,
        layered: under_home(&BUILT_LATER),
        network: inputs.network.clone(),
        tools: inputs.tools.clone(),
        publish: None,
        docker: None,
        ssh_agent: None,
        git_config: Vec::new(),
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

    // the sandbox's own checkouts and state only: another thread's worktree `.env` hides too;
    // a checkout that is $HOME keeps 0 key file of it visible
    let keep: Vec<PathBuf> = inputs
        .checkouts
        .iter()
        .filter(|dir| !is_home(dir, home))
        .chain(&inputs.state)
        .cloned()
        .collect();

    hide.extend(env_files(inputs));
    hide.extend(inputs.session.iter().cloned());
    hide.extend(super::home::home_secrets(home, &keep));
    hide.extend(
        HARNESS_CREDENTIALS
            .iter()
            .map(|name| home.join(name))
            .filter(|login| !inputs.state.iter().any(|state| login.starts_with(state))),
    );

    hide.extend(inputs.run.iter().flat_map(|run| {
        [super::network::PROXIES, super::network::PORTS, super::docker::SOCKETS].map(|name| run.join(name))
    }));

    hide
}

/// What in the checkouts and their git dirs runs a program or names a rule outside the
/// sandbox: read only.
fn repo_guards(inputs: &Inputs) -> Vec<PathBuf> {
    let mut protect = Vec::new();

    // the other worktrees' git dirs in a shared one, as a whole (the own one is a write path:
    // it wins inside); in reach of the agent (`repo_worktrees`): what runs or names a git dir
    let closed = peers(inputs).is_none();

    for dir in &inputs.git_dirs {
        protect.extend(["config", "hooks"].map(|name| dir.join(name)));
        protect.extend(super::worktrees::GUARDED.map(|name| dir.join(name)));
        protect.extend(closed.then(|| dir.join("worktrees")));
        protect.extend(submodule_guards(dir));
    }

    let shared: Vec<&PathBuf> = inputs.git_dirs.iter().filter(|dir| is_shared(dir)).collect();
    let main_checkout = inputs.checkouts.iter().any(|checkout| checkout.join(".git").is_dir());

    for common in shared {
        // remote-tracking refs: the Changes view, the checks and a new thread's base read
        // `origin/*` (fetch, pull and push run in the host: the agent never writes them). Git
        // packs refs into `packed-refs`: a line there moves `origin/main` as well (the agent's
        // commits write loose refs; deleting a packed branch fails for it)
        protect.extend([
            common.join("refs/remotes"),
            common.join("packed-refs"),
            common.join(super::git::ALTERNATES),
            // the owner's lefthook runs these scripts: the host clones them
            common.join(crate::engine::lefthook_remotes::DIR),
        ]);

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
        protect.extend(checkout_guards(checkout, &inputs.home));
    }

    protect
}

/// What in CHECKOUT names its git dir, judges the agent or runs later as the owner.
fn checkout_guards(checkout: &Path, home: &Path) -> Vec<PathBuf> {
    let mut protect = Vec::new();

    // a worktree's `.git` file (a dir: the main checkout's own git dir, written by git)
    if checkout.join(".git").is_file() {
        protect.push(checkout.join(".git"));
    }

    // the dir too: a renamed `.codehead` would leave its read-only files behind
    protect.push(checkout.join(".codehead"));
    protect.extend(JUDGED.map(|name| checkout.join(".codehead").join(name)));
    protect.extend(runs_later(checkout, home));

    protect
}

/// The other worktrees of the checkouts' repos the agent reaches. None: 0 reach (a job's
/// policy, or `private`: other worktrees stay hidden).
fn peers(inputs: &Inputs) -> Option<Vec<Linked>> {
    let linked = inputs.linked.as_ref()?;

    (inputs.access.template() != Template::Private).then(|| super::worktrees::peers(linked, &inputs.git_dirs))
}

/// The reach into PEERS (`worktrees::reach`): codehead's worktrees dir of each of the thread's
/// repos takes the checkout of a new worktree.
fn repo_worktrees(inputs: &Inputs, peers: &[Linked]) -> super::worktrees::Reach {
    let roots: Vec<PathBuf> = own_repos(inputs)
        .iter()
        .filter_map(|repo| repo.file_name())
        .map(|name| inputs.worktrees.join(name))
        .collect();

    let guards = |checkout: &Path| peer_guards(inputs, checkout);

    super::worktrees::reach(peers, roots, &inputs.checkouts, &guards)
}

/// What in the peer CHECKOUT stays read only. A tool's own worktree (`worktrees::scratch`): its
/// `.git` file only. 0 harness runs there as the owner, and the tool's `git reset --hard` must
/// rewrite the repo's `.cursor/skills`, `.claude/commands`.
fn peer_guards(inputs: &Inputs, checkout: &Path) -> Vec<PathBuf> {
    let guards = checkout_guards(checkout, &inputs.home);

    if !super::worktrees::scratch(checkout, &inputs.home, &temp_dirs()) {
        return guards;
    }

    guards
        .into_iter()
        .filter(|path| path.file_name().is_some_and(|name| name == ".git"))
        .collect()
}

/// The hooks dir host-side git runs for each of CHECKOUTS (COMMON: the shared git dir), and its
/// parent when that lies in a checkout: husky's `.husky/_` runs `.husky/<hook>`. Never COMMON
/// itself (the default `.git/hooks`): git writes its own dir, its programs are guarded one by one.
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
        .filter(|parent| inside(parent) && *parent != common)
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
pub(super) fn session_paths() -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut session = crate::infra::sandbox::session_sockets();

    if let Ok(keys) = crate::engine::auth::ensure_keys_dir() {
        session.push(keys);
    }

    // the scratch dirs: another thread's side-job answer, a check's report
    session.push(crate::engine::run_dir().join(crate::infra::paths::SCRATCH));

    // codehead's own temp files: the owner's prompt, other threads' index copies and setup logs
    if let Ok(host) = crate::engine::ensure_host_temp_dir() {
        session.push(host);
    }

    (session, vec![crate::engine::run_dir()])
}

/// codehead's own files: the settings, the agents, flows, thread records, the shims.
pub(crate) fn codehead_files() -> Vec<PathBuf> {
    let mut files = vec![
        crate::infra::config::path(),
        crate::engine::config_dir(),
        crate::engine::shared_dir(),
        crate::engine::data_dir(),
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
/// A checkout that is $HOME holds every repo there: it makes 0 of them its own.
fn others(inputs: &Inputs) -> Vec<PathBuf> {
    let own: Vec<PathBuf> = inputs
        .checkouts
        .iter()
        .filter(|dir| !is_home(dir, &inputs.home))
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

/// 1 of the checkouts is $HOME: a thread without a repo.
fn home_thread(inputs: &Inputs) -> bool {
    inputs.checkouts.iter().any(|dir| is_home(dir, &inputs.home))
}

/// What `open` keeps read only in the $HOME it writes: the shell's startup files, the other
/// repos' git programs and what runs later in them.
fn home_guards(inputs: &Inputs) -> Vec<PathBuf> {
    let others = others(inputs);
    let mut protect: Vec<PathBuf> = AUTOSTART.iter().map(|name| inputs.home.join(name)).collect();

    protect.extend(others.iter().flat_map(|repo| git_guard(repo)));
    protect.extend(others.iter().flat_map(|repo| runs_later(repo, &inputs.home)));

    protect
}

fn real(path: &Path) -> Option<PathBuf> {
    path.canonicalize().ok()
}

/// `.env*` files outside the checkouts (`env_files`): in the main checkouts of their repos, in
/// the other worktrees the agent writes (their `.env` stays the other thread's), in $HOME.
fn env_files(inputs: &Inputs) -> Vec<PathBuf> {
    let own: Vec<PathBuf> = inputs.checkouts.iter().filter_map(|dir| real(dir)).collect();
    let mut roots: Vec<PathBuf> = inputs
        .checkouts
        .iter()
        .filter_map(|dir| crate::domain::threads::repo_root(dir))
        .filter_map(|root| real(root.as_path()))
        .filter(|root| !own.contains(root))
        .collect();

    roots.extend(peers(inputs).into_iter().flatten().map(|peer| peer.checkout));

    // a thread in $HOME: the other repos lie in its checkout, their `.env` stays theirs
    if home_thread(inputs) {
        roots.extend(others(inputs));
    }

    roots.dedup();

    super::env_files::env_files(&roots, &inputs.home, &own)
}

/// The repos of the other threads and of the home repo's list, outside thread THREAD (the home
/// repo itself stays: every agent reads its AGENTS.md).
pub(crate) fn other_repos(thread: &str) -> Vec<PathBuf> {
    let home_repo = crate::infra::config::home_repo().and_then(|path| real(&path));
    let mut repos: Vec<PathBuf> = crate::infra::home::repos().into_iter().map(|repo| repo.path).collect();

    for other in crate::engine::store::all()
        .into_iter()
        .filter(|other| other.id != thread)
    {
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
    spec: &crate::engine::harness::Spec,
    harness: &crate::engine::harnesses::Harness,
) -> Option<(Backend, Policy)> {
    let settings = crate::infra::config::sandbox();
    let thread = crate::engine::store::load(spec.thread);
    let tier = crate::engine::remote::tier_of(thread.as_ref());

    if tier == Tier::Off || spec.agent.sandbox_off(thread.as_ref()) {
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

    let linked = super::worktrees::ready(&git_dirs, &checkouts);

    ensure_caches(&home);

    let (session, run) = session_paths();
    let state = state_dirs(&home, harness);
    let network = network(&backend, spec.thread, &settings);
    let tools = super::network::tools(&backend, spec.thread, &settings);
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
        worktrees: crate::engine::data_dir().join("worktrees"),
        linked: Some(linked),
        codehead: codehead_files(),
        access: crate::domain::sandbox_access::effective(
            &crate::domain::sandbox_access::defaults_in(&settings, repo.as_deref()),
            &own,
        ),
        network,
        tools,
        session,
        run,
    };

    let mut policy = build(&inputs);

    policy.publish = block.and_then(|(family, first)| published(&backend, &family, first, &policy.network));
    policy
        .write
        .extend(policy.publish.iter().map(|publish| publish.dir.clone()));

    super::docker::attach(&backend, spec.thread, &mut policy);
    super::ssh_agent::attach(&backend, &mut policy);
    super::hooks::attach(&inputs.checkouts, &mut policy);

    Some((backend, policy))
}

/// The container of a harness in the checkout DIR of THREAD: its setup snapshot, else the
/// repo's devcontainer image (a Dockerfile: built now when the setup did not), else the
/// `container_image` setting. None: 0 docker / podman, or the build failed (the card says so).
fn container_of(
    dir: &Path,
    thread: Option<&crate::engine::store::Thread>,
) -> Option<crate::infra::sandbox::container::Container> {
    use crate::infra::sandbox::container;

    let engine = container::engine().ok()?;
    let source = container::source(dir, &crate::infra::config::container_image());
    let snapshot = thread.and_then(|thread| thread.setup_image.as_deref());
    let image =
        container::image_now(&engine, &source, snapshot).or_else(|| container::prepare(&engine, &source).ok())?;

    Some(container::Container { engine, image })
}

/// HARNESS's state dirs under HOME, made when missing (a file: only when there).
pub(super) fn state_dirs(home: &Path, harness: &crate::engine::harnesses::Harness) -> Vec<PathBuf> {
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

#[cfg(test)]
#[path = "sandbox_policy_home_tests.rs"]
mod home_tests;

#[cfg(test)]
#[path = "sandbox_policy_thread_tests.rs"]
mod thread_tests;
