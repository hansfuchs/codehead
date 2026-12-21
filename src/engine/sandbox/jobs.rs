//! The sandboxes of codehead's own jobs in a checkout: each runs code the agent wrote, never as the owner.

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

/// The sandbox of the checks codehead runs in DIR, git read only. Ok(None): off. Err: on, but 0 OS sandbox here.
pub(crate) fn for_checks(dir: &Path, writes: &[PathBuf]) -> Result<Option<(Backend, Policy)>, String> {
    Ok(job(dir)?.map(|job| read_only(job, dir, writes, Vec::new())))
}

/// The sandbox of a side job: 0 write in DIR, where the agent may have put a plugin the harness runs at its start.
pub(crate) fn for_side_job(
    dir: &Path,
    harness: &crate::engine::harnesses::Harness,
    account: Option<&str>,
    writes: &[PathBuf],
) -> Result<Option<(Backend, Policy)>, String> {
    let state = state_dirs(&crate::infra::config::home(), harness, account);

    Ok(job(dir)?.map(|job| read_only(job, dir, writes, state)))
}

/// The sandbox of a worktree's setup script: as the commit hooks', plus `setup_read` (relative to ROOT) read.
pub(crate) fn for_setup(checkout: &Path, root: &Path) -> Result<Option<(Backend, Policy)>, String> {
    let readable = crate::infra::config::sandbox().setup_read;

    Ok(job(checkout)?.map(|job| setup(job, checkout, root, &readable)))
}

/// The sandbox of the repo's commit hooks in DIR: the agent wrote what they run (`package.json`, `.husky`).
pub(crate) fn for_hooks(dir: &Path) -> Result<Option<(Backend, Policy)>, String> {
    Ok(job(dir)?.map(|job| hooks(job, dir)))
}

/// `-c user.email=…` of the space of DIR's thread, for the owner's commit there. 0 space: none.
pub(crate) fn commit_identity(dir: &Path) -> Vec<String> {
    let thread = super::walls::job_thread(dir);

    crate::engine::space_remotes::thread_config(thread.as_ref())
        .into_iter()
        .flat_map(|(key, value)| ["-c".to_string(), format!("{key}={value}")])
        .collect()
}

/// The OS sandbox for a job. Ok(None): off (always in tests: bwrap may be unable to start). Err: on, 0 sandbox here.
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

/// The hooks' policy: HEAD and every ref read only too, the owner's commit goes on top of what HEAD names.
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

/// The `read` template in DIR: writes in WRITES (its git dirs `GIT_DIRS` guarded), STATE, temp and caches.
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
