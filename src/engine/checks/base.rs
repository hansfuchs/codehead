//! The base's results: the merge-base with the default branch, checked once per commit in 1
//! detached worktree per repo (its build cache stays warm), cached under the data dir.

use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::ledger::BaseRuns;
use super::{Config, Run};

/// The commit the branch in DIR forked from: merge-base with origin/HEAD, origin/main or
/// origin/master; else HEAD.
pub(crate) fn commit(dir: &Path) -> Option<String> {
    let default = ["origin/HEAD", "origin/main", "origin/master"]
        .into_iter()
        .find(|rev| git(dir, &["rev-parse", "--verify", "--quiet", rev]).is_some());

    default
        .and_then(|rev| git(dir, &["merge-base", "HEAD", rev]))
        .or_else(|| git(dir, &["rev-parse", "HEAD"]))
        .map(|commit| commit.trim().to_string())
        .filter(|commit| !commit.is_empty())
}

/// The base's runs of CONFIG at COMMIT: from the cache, else run now (blocking, minutes).
pub(crate) fn runs(dir: &Path, commit: &str, config: &Config, check: impl Fn(&Path) -> Vec<Run>) -> BaseRuns {
    let cache = cache_file(dir, commit, config);

    if let Some(cached) = std::fs::read(&cache)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<BaseRuns>(&bytes).ok())
    {
        return cached;
    }

    // 1 base worktree per repo: 2 threads never check out 2 commits in it at once
    let held = crate::engine::lock(&repo_dir(dir).join("base.lock"), true).ok();

    let (runs, checked) = match checkout(dir, commit) {
        Ok(worktree) => (check(&worktree), true),
        Err(error) => (vec![Run::skipped(super::Kind::Test, format!("base: {error}"))], false),
    };

    drop(held);

    let base = BaseRuns {
        commit: commit.to_string(),
        runs,
    };

    // a failed checkout: tried again next time
    if checked && let Ok(bytes) = serde_json::to_vec_pretty(&base) {
        let _ = crate::engine::write_atomic(&cache, &bytes);
    }

    base
}

/// The repo's folder under `<data>/checks`: 1 per git common dir.
fn repo_dir(dir: &Path) -> PathBuf {
    let common = git(dir, &["rev-parse", "--path-format=absolute", "--git-common-dir"]).unwrap_or_default();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();

    common.trim().hash(&mut hasher);
    crate::engine::data_dir()
        .join("checks")
        .join(format!("{:016x}", hasher.finish()))
}

/// The cache file of COMMIT: the commands are part of the key (an edited `checks.toml` runs
/// the base again).
fn cache_file(dir: &Path, commit: &str, config: &Config) -> PathBuf {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();

    config.commands().hash(&mut hasher);
    repo_dir(dir).join(format!("{commit}-{:016x}.json", hasher.finish()))
}

/// The repo's base worktree, detached at COMMIT (made on first use; a broken one is made again:
/// its repo moved, its git dir went).
fn checkout(dir: &Path, commit: &str) -> Result<PathBuf, String> {
    let worktree = repo_dir(dir).join("base");

    if worktree.join(".git").exists() && git(&worktree, &["checkout", "--detach", "--force", commit]).is_some() {
        git(&worktree, &["clean", "-fdq"]);
        return Ok(worktree);
    }

    let _ = std::fs::remove_dir_all(&worktree);

    git(dir, &["worktree", "prune"]);

    let path = worktree.to_string_lossy().into_owned();

    git(dir, &["worktree", "add", "--detach", &path, commit]).ok_or("git worktree add failed")?;

    Ok(worktree)
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;

    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}
