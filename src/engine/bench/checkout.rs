//! The 2 bench checkouts of a repo: the base (1 per repo, detached at the base commit, its
//! builds cached per commit + build + machine) and the branch (1 per thread, a snapshot of the
//! thread's worktree tree). Both under `<data>/bench/<repo>`, apart from the agents' worktrees:
//! a bench never builds where an agent works.

use std::collections::BTreeSet;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub(crate) use crate::infra::git::stdout as git;
use serde::{Deserialize, Serialize};

/// What the base worktree holds: its commit, the builds done there (cache keys).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct BaseState {
    commit: String,
    built: BTreeSet<String>,
}

/// The repo's folder under `<data>/bench`: 1 per git common dir.
pub(crate) fn repo_dir(dir: &Path) -> PathBuf {
    let common = git(dir, &["rev-parse", "--path-format=absolute", "--git-common-dir"]).unwrap_or_default();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();

    common.trim().hash(&mut hasher);
    crate::engine::data_dir()
        .join("bench")
        .join(format!("{:016x}", hasher.finish()))
}

/// The base cache key of BUILD at COMMIT on this machine.
pub(crate) fn cache_key(commit: &str, build: &str, fingerprint: &str) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();

    build.hash(&mut hasher);
    format!("{commit}-{:016x}-{fingerprint}", hasher.finish())
}

/// The base worktree of DIR's repo at COMMIT (the caller holds `base.lock`).
pub(crate) fn base(dir: &Path, commit: &str) -> Result<PathBuf, String> {
    let root = repo_dir(dir);
    let worktree = root.join("base");
    let state = read_state(&root);

    if state.commit == commit && worktree.join(".git").exists() {
        return Ok(worktree);
    }

    detached(dir, &worktree, commit)?;
    write_state(
        &root,
        &BaseState {
            commit: commit.to_string(),
            built: BTreeSet::new(),
        },
    );

    Ok(worktree)
}

/// The base worktree holds a build of KEY already: the build is skipped.
pub(crate) fn base_built(dir: &Path, key: &str) -> bool {
    read_state(&repo_dir(dir)).built.contains(key)
}

pub(crate) fn mark_base_built(dir: &Path, key: &str) {
    let root = repo_dir(dir);
    let mut state = read_state(&root);

    state.built.insert(key.to_string());
    write_state(&root, &state);
}

pub(crate) fn base_lock(dir: &Path) -> PathBuf {
    repo_dir(dir).join("base.lock")
}

/// Thread ID's branch worktree, at TREE (its files exactly, ignored files such as `target/` kept).
pub(crate) fn branch(dir: &Path, id: &str, base_commit: &str, tree: &str) -> Result<PathBuf, String> {
    let worktree = repo_dir(dir).join("threads").join(id);

    if !worktree.join(".git").exists() {
        detached(dir, &worktree, base_commit)?;
    }

    // a worktree of a gone repo at the same path (a test repo, a pid again in a sandbox) keeps
    // its `.git` but 0 objects of TREE: made anew once
    if git(&worktree, &["read-tree", "-u", "--reset", tree]).is_none() {
        let _ = std::fs::remove_dir_all(&worktree);

        detached(dir, &worktree, base_commit)?;
        git(&worktree, &["read-tree", "-u", "--reset", tree]).ok_or("git read-tree of the branch snapshot failed")?;
    }

    git(&worktree, &["clean", "-fdq"]);

    // the sweep's clock (`domain::threads::sweep_bench_checkouts`): a checkout unused for a day goes
    if let Ok(dir) = std::fs::File::open(&worktree) {
        let _ = dir.set_modified(std::time::SystemTime::now());
    }

    Ok(worktree)
}

/// The branch checkouts of every repo: (thread id, dir).
pub(crate) fn branch_checkouts() -> Vec<(String, PathBuf)> {
    let Ok(repos) = std::fs::read_dir(crate::engine::data_dir().join("bench")) else {
        return Vec::new();
    };

    repos
        .flatten()
        .filter_map(|repo| std::fs::read_dir(repo.path().join("threads")).ok())
        .flat_map(Iterator::flatten)
        .filter(|checkout| checkout.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|checkout| (checkout.file_name().to_string_lossy().into_owned(), checkout.path()))
        .collect()
}

/// WORKTREE detached at COMMIT: checked out again in place, else made anew.
fn detached(dir: &Path, worktree: &Path, commit: &str) -> Result<(), String> {
    if worktree.join(".git").exists() && git(worktree, &["checkout", "--detach", "--force", commit]).is_some() {
        git(worktree, &["clean", "-fdq"]);
        return Ok(());
    }

    let _ = std::fs::remove_dir_all(worktree);

    git(dir, &["worktree", "prune"]);

    let path = worktree.to_string_lossy().into_owned();

    git(dir, &["worktree", "add", "--detach", &path, commit])
        .map(|_| ())
        .ok_or_else(|| "git worktree add failed".to_string())
}

/// BUILD in WORKTREE, at most TIMEOUT. Err: the tail of its output.
pub(crate) fn build(worktree: &Path, build: &str, timeout: Duration) -> Result<(), String> {
    if build.trim().is_empty() {
        return Ok(());
    }

    let output = crate::engine::checks::shell(worktree, build, timeout)?;

    if output.timed_out {
        return Err(format!("build: timeout after {} min", timeout.as_secs() / 60));
    }

    if !output.passed() {
        let digest = crate::domain::ship::digest(&output.text);
        let tail: String = digest.chars().take(300).collect();

        return Err(format!("build failed: {tail}"));
    }

    Ok(())
}

fn read_state(root: &Path) -> BaseState {
    std::fs::read(root.join("base.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write_state(root: &Path, state: &BaseState) {
    if let Ok(bytes) = serde_json::to_vec_pretty(state) {
        let _ = crate::engine::write_atomic(&root.join("base.json"), &bytes);
    }
}
