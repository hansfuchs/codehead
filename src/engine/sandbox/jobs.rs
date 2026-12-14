//! The sandboxes of codehead's own jobs in a checkout: the checks, the side jobs, the repo's
//! commit hooks, a worktree's setup. Each runs code the agent wrote, never as the owner.

use std::path::{Path, PathBuf};

use super::git::{ensure_guarded, git_dirs};
use super::home::state_dirs;
use super::network::network;
use super::policy::{Inputs, build, codehead_files, session_paths};
use super::walls::Walls;
use crate::domain::sandbox_access::{Access, Template};
use crate::infra::sandbox::{Backend, Network, Policy};

/// Where a job runs: the OS sandbox and its network.
pub(super) struct Job {
    pub backend: Backend,
    pub network: Network,
    /// The walls of its thread's space (`walls::of_job`).
    pub walls: Walls,
    /// Its git's config: the space's git identity (`space_remotes::sandbox_config`).
    pub git_config: Vec<(String, String)>,
}

/// The sandbox of the checks codehead runs in DIR (the ledger, the benches): writes in WRITES
/// (DIR; a bench: its 2 sides and its output dir), temp and caches, reads the rest (template
/// `read`, the owner's rules on top); secrets hidden; the network of the agents (a test run
/// fetches; strict: through the proxy). Their git (a `.git` dir or file, the shared git dir)
/// stays read only: a check is the agent's code, a moved ref or a hook there would reach the
/// owner's next git call. Ok(None): off. Err: on, but 0 OS sandbox here (the agent wrote the
/// checks: they never run unsandboxed).
pub(crate) fn for_checks(dir: &Path, writes: &[PathBuf]) -> Result<Option<(Backend, Policy)>, String> {
    Ok(job(dir)?.map(|job| read_only(job, dir, writes, Vec::new())))
}

/// The sandbox of a side job (a review, a commit message) of HARNESS on ACCOUNT in DIR: the
/// checks' with 0 write in DIR (WRITES only: its answer file), the harness's state written. The
/// agent wrote DIR: a project plugin or hook there (`.opencode/plugin`, `opencode.json`) runs
/// when the harness starts.
pub(crate) fn for_side_job(
    dir: &Path,
    harness: &crate::engine::harnesses::Harness,
    account: Option<&str>,
    writes: &[PathBuf],
) -> Result<Option<(Backend, Policy)>, String> {
    let state = state_dirs(&crate::infra::config::home(), harness, account);

    Ok(job(dir)?.map(|job| read_only(job, dir, writes, state)))
}

/// The sandbox of a worktree's setup script in CHECKOUT: as the commit hooks' (the checkout and
/// its git dirs written: a submodule update, an install), plus the paths of `setup_read` read
/// (relative: to ROOT, the main checkout). Its `.env` copy reads a hidden file else: an empty
/// copy, which codehead puts back (`worktree_setup::restore_emptied`).
pub(crate) fn for_setup(checkout: &Path, root: &Path) -> Result<Option<(Backend, Policy)>, String> {
    let readable = crate::infra::config::sandbox().setup_read;

    Ok(job(checkout)?.map(|job| setup(job, checkout, root, &readable)))
}

/// The sandbox of the repo's commit hooks in DIR (a changes-view commit): the checkout and its
/// git dirs written (a hook stages files: the index, objects), their config, hooks and refs
/// read only (`policy::build` of its git dirs); the rest as for the checks. The agent wrote
/// what a hook runs (`package.json` scripts, `.husky`): it never runs as the owner.
/// Ok(None): off.
pub(crate) fn for_hooks(dir: &Path) -> Result<Option<(Backend, Policy)>, String> {
    Ok(job(dir)?.map(|job| hooks(job, dir)))
}

/// `-c user.email=…` of the space of DIR's thread (`walls::job_thread`): the owner's commit there
/// (a changes-view commit) as the space's identity. 0 space: none.
pub(crate) fn commit_identity(dir: &Path) -> Vec<String> {
    let thread = super::walls::job_thread(dir);

    crate::engine::space_remotes::thread_config(thread.as_ref())
        .into_iter()
        .flat_map(|(key, value)| ["-c".to_string(), format!("{key}={value}")])
        .collect()
}

/// The OS sandbox for a job. Ok(None): the sandbox is off (tests: always, where bwrap may be
/// there but unable to start; the policies have tests of their own). Err: on, 0 sandbox here.
fn job(dir: &Path) -> Result<Option<Job>, String> {
    let settings = crate::infra::config::sandbox();
    if settings.tier == "off" || cfg!(test) {
        return Ok(None);
    }

    let backend = crate::infra::sandbox::backend()?;
    let network = network(&backend, "checks", &settings);
    let thread = super::walls::job_thread(dir);

    Ok(Some(Job {
        backend,
        network,
        walls: super::walls::of_job(dir, thread.as_ref()),
        git_config: crate::engine::space_remotes::thread_config(thread.as_ref()),
    }))
}

/// The checks' policy (`for_checks`): every git dir of WRITES read only.
pub(super) fn read_only(job: Job, dir: &Path, writes: &[PathBuf], state: Vec<PathBuf>) -> (Backend, Policy) {
    let (backend, mut policy) = job_policy(job, dir, writes, Vec::new(), state);

    policy
        .protect
        .extend(writes.iter().map(|checkout| checkout.join(".git")));
    (backend, policy)
}

/// The hooks' policy (`for_hooks`): HEAD and every ref read only too (the owner's commit goes on
/// top of what HEAD names).
pub(super) fn hooks(job: Job, dir: &Path) -> (Backend, Policy) {
    // the git dirs: written as git dirs (`policy::build` guards their programs), never as checkouts
    let git_dirs = git_dirs(dir);
    let writes = [dir.to_path_buf()];

    ensure_guarded(&git_dirs, &writes);
    let (backend, mut policy) = job_policy(job, dir, &writes, git_dirs.clone(), Vec::new());

    policy
        .protect
        .extend(git_dirs.iter().flat_map(|git| [git.join("HEAD"), git.join("refs")]));

    (backend, policy)
}

/// The setup's policy (`for_setup`): the hooks' plus READABLE (relative: to ROOT) read.
pub(super) fn setup(job: Job, checkout: &Path, root: &Path, readable: &[String]) -> (Backend, Policy) {
    let (backend, mut policy) = hooks(job, checkout);

    policy.read.extend(readable.iter().map(|path| setup_path(root, path)));
    (backend, policy)
}

/// A `setup_read` PATH: `~/x` under $HOME, else relative to ROOT (the main checkout).
fn setup_path(root: &Path, path: &str) -> PathBuf {
    if path.starts_with('~') {
        crate::infra::config::expand(path)
    } else {
        root.join(path)
    }
}

/// The `read` template in DIR: writes in WRITES (its git dirs `GIT_DIRS` guarded) and STATE,
/// temp and caches.
fn job_policy(
    job: Job,
    dir: &Path,
    writes: &[PathBuf],
    git_dirs: Vec<PathBuf>,
    state: Vec<PathBuf>,
) -> (Backend, Policy) {
    let settings = crate::infra::config::sandbox();
    let (session, run) = session_paths();
    let inputs = Inputs {
        home: crate::infra::config::home(),
        git_dirs,
        checkouts: writes.to_vec(),
        state,
        others: Vec::new(),
        worktrees: crate::engine::data_dir().join("worktrees"),
        // a job runs code the agent wrote: 0 reach into the repo's other worktrees
        linked: None,
        codehead: codehead_files(),
        access: crate::domain::sandbox_access::effective(
            &crate::domain::sandbox_access::defaults_in(&settings, crate::domain::threads::repo_root(dir).as_deref()),
            &Access {
                template: Some(Template::Read),
                rules: Vec::new(),
            },
        ),
        network: job.network,
        // the jobs are no agent: 0 harness, 0 shell of its own
        tools: None,
        session,
        run,
    };

    let mut policy = build(&inputs);

    super::walls::apply(&job.walls, &super::walls::keep(&inputs), &mut policy);
    policy.git_config.extend(job.git_config);

    super::docker::attach(&job.backend, "checks", &mut policy);

    (job.backend, policy)
}

#[cfg(test)]
#[path = "sandbox_jobs_tests.rs"]
mod tests;
