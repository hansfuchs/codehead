//! What an archive puts at risk: it deletes worktree files, and a git stash keeps only uncommitted ones.

use std::collections::HashMap;

use super::{Path, PathBuf, current_branch, git, repo_of, store};
use crate::domain::landed::{self, Land, PrSeen};
use crate::domain::naming::counted;

/// What an archive would delete or leave unmerged (empty: 0 risk). Err: it must not run, another thread is inside.
pub(crate) fn of(thread: &store::Thread) -> Result<Vec<String>, String> {
    let mut lines = Vec::new();

    for (dir, label) in dropped(thread) {
        let risks = of_dir(&thread.id, &dir, true)?;

        lines.extend(risks.into_iter().map(|line| match &label {
            Some(label) => format!("worktree {label}: {line}"),
            None => line,
        }));
    }

    Ok(lines)
}

/// What a delete of thread ID loses for good. Its branch with unpushed commits stays: no risk.
pub(crate) fn delete_risks(id: &str) -> Result<Vec<String>, String> {
    let thread = store::load(id).ok_or_else(|| format!("no thread {id}"))?;

    let mut lines = match own(&thread) {
        Some(dir) => of_dir(id, &dir, false)?,
        None => Vec::new(),
    };

    let stashed = crate::domain::changes::stash::read(id).len();

    if stashed > 0 {
        lines.push(format!("stash of the changes view: {}", counted(stashed, "entry")));
    }

    Ok(lines)
}

/// What a delete of worktree DIR, of 0 threads, loses for good.
pub(crate) fn dir_delete_risks(dir: &Path) -> Result<Vec<String>, String> {
    of_dir("", dir, false)
}

/// The risks of worktree DIR of thread ID, those of the worktrees in it first. BRANCH: its own branch goes too.
fn of_dir(id: &str, dir: &Path, branch: bool) -> Result<Vec<String>, String> {
    let prs = landed::prs_of(id);
    let others = super::extra_worktrees::open_dirs_of_others(id);
    let nested = super::extra_worktrees::nested_worktrees(dir);
    if let Some(shared) = nested.iter().find(|path| others.contains(path)) {
        return Err(format!("{}: another open thread works in it", name(shared)));
    }

    let mut lines: Vec<String> = nested
        .iter()
        .filter_map(|path| nested_worktree(path, &prs).map(|line| format!("worktree {}: {line}", name(path))))
        .collect();

    if branch {
        lines.extend(unmerged(dir, &prs));
    }

    lines.extend(submodules(dir));
    lines.extend(nested_repos(dir, &nested));
    lines.extend(ignored_files(dir));

    Ok(lines)
}

/// THREAD's own linked worktree; None: another open thread works in it too, so it stays.
fn own(thread: &store::Thread) -> Option<PathBuf> {
    let dir = Path::new(thread.worktree.as_deref()?);
    if !dir.is_dir() || !super::linked_worktree(dir) || super::in_use(dir, &thread.id) {
        return None;
    }

    std::fs::canonicalize(dir).ok()
}

/// The checkouts an archive drops: its linked worktree (label None) and extra ones 0 other open thread works in.
fn dropped(thread: &store::Thread) -> Vec<(PathBuf, Option<String>)> {
    own(thread)
        .map(|dir| (dir, None))
        .into_iter()
        .chain(
            super::extra_worktrees::extras(thread)
                .into_iter()
                .filter(|extra| !extra.shared)
                .map(|extra| (extra.path, Some(extra.name))),
        )
        .collect()
}

fn name(path: &Path) -> String {
    path.file_name()
        .map_or_default(|name| name.to_string_lossy().into_owned())
}

/// The branch of DIR, its commits not in the base: 0 remote, no PR, an open PR.
fn unmerged(dir: &Path, prs: &[PrSeen]) -> Option<String> {
    let what = match landed::checkout(dir, None, false, prs, &mut HashMap::new()) {
        Land::Unpushed(count) => format!("{} on 0 remote, not merged", counted(count, "commit")),
        Land::Unmerged => "commits pushed, not merged".into(),
        Land::PrOpen(pr) => format!("{pr} open, not merged"),
        _ => return None,
    };

    Some(format!("branch {}: {what}", current_branch(dir)))
}

/// The count of `git ARGS` in DIR (0: a failure).
fn count(dir: &Path, args: &[&str]) -> usize {
    let (ok, out, _) = git(dir, args);

    if ok { out.trim().parse().unwrap_or(0) } else { 0 }
}

/// The work of checkout DIR git keeps 0 copy of; LOCAL: `git rev-list` args. None: 0 work.
fn work(dir: &Path, local: &[&str]) -> Option<String> {
    let dirty = landed::dirty_count(dir);
    let mut args = vec!["rev-list", "--count"];

    args.extend(local);

    let commits = count(dir, &args);

    match (dirty, commits) {
        (0, 0) => None,
        (dirty, 0) => Some(counted(dirty, "uncommitted file")),
        (0, commits) => Some(format!("{} on 0 remote", counted(commits, "commit"))),
        (dirty, commits) => Some(format!(
            "{} · {} on 0 remote",
            counted(dirty, "uncommitted file"),
            counted(commits, "commit")
        )),
    }
}

/// On a branch, the drop stashes the files of nested worktree PATH; detached, its files and loose commits go.
fn nested_worktree(path: &Path, prs: &[PrSeen]) -> Option<String> {
    let branch = current_branch(path);
    if !branch.is_empty() && branch != "(detached)" {
        return unmerged(path, prs);
    }

    work(path, &["HEAD", "--not", "--branches", "--tags", "--remotes"]).map(|line| format!("detached · {line}"))
}

/// The initialized submodules of DIR (recursive) with work on 0 remote.
fn submodules(dir: &Path) -> Vec<String> {
    git(dir, &["submodule", "status", "--recursive"])
        .1
        .lines()
        .filter(|line| !line.starts_with('-'))
        .filter_map(|line| {
            // ` <hash> <path> (<describe>)`: a path may hold spaces
            let (_, path) = line.get(1..)?.split_once(' ')?;

            Some(path.rsplit_once(" (").map_or(path, |(path, _)| path))
        })
        .filter_map(|path| {
            let line = work(&dir.join(path), &["HEAD", "--branches", "--not", "--remotes"])?;

            Some(format!("submodule {path}: {line}"))
        })
        .collect()
}

/// Uncommitted files and unpushed commits of git repos inside DIR, without NESTED: `of` reads those.
fn nested_repos(dir: &Path, nested: &[PathBuf]) -> Vec<String> {
    let listed = |extra: &[&str]| {
        let mut args = vec!["ls-files", "--others", "--exclude-standard", "-z"];

        args.extend(extra);
        git(dir, &args).1
    };

    let untracked = listed(&[]);

    // a nested repo in an ignored dir: the ignored dir only (`--directory`)
    let ignored = listed(&["--ignored", "--directory"]);

    untracked
        .split('\0')
        .chain(ignored.split('\0'))
        .filter(|entry| entry.ends_with('/'))
        .filter_map(|entry| {
            let path = dir.join(entry.trim_end_matches('/'));
            let canon = std::fs::canonicalize(&path).ok()?;
            if !path.join(".git").exists() || nested.contains(&canon) {
                return None;
            }

            // a linked worktree of another repo: its branches stay in that repo
            let local: &[&str] = if path.join(".git").is_dir() {
                &["--all", "--not", "--remotes"]
            } else {
                &["HEAD", "--not", "--branches", "--tags", "--remotes"]
            };

            Some(format!(
                "nested repo {}: {}",
                entry.trim_end_matches('/'),
                work(&path, local)?
            ))
        })
        .collect()
}

/// Ignored files of DIR, as 0 stash keeps them; without build output, copies of the main checkout and OS / editor files.
fn ignored_files(dir: &Path) -> Option<String> {
    let main = repo_of(dir);
    let listed = git(
        dir,
        &[
            "ls-files",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
            "-z",
        ],
    )
    .1;

    let files: Vec<&str> = listed
        .split('\0')
        .filter(|entry| !entry.is_empty() && !made_again(dir, entry))
        .filter(|entry| !entry.ends_with(".DS_Store") && !crate::infra::stray_paths::transient(entry))
        .filter(|entry| {
            !main
                .as_ref()
                .is_some_and(|main| same_file(&main.join(entry), &dir.join(entry)))
        })
        .collect();

    let shown: Vec<&str> = files.iter().take(3).copied().collect();
    let more = files.len().saturating_sub(shown.len());

    match (files.len(), more) {
        (0, _) => None,
        (count, 0) => Some(format!("{}: {}", counted(count, "ignored file"), shown.join(", "))),
        (count, more) => Some(format!(
            "{}: {} +{more}",
            counted(count, "ignored file"),
            shown.join(", ")
        )),
    }
}

/// Ignored dirs a build or a package manager makes again.
const BUILD_DIRS: [&str; 26] = [
    "node_modules",
    "target",
    "dist",
    "build",
    "out",
    "coverage",
    "vendor",
    "venv",
    ".venv",
    "__pycache__",
    ".cache",
    ".next",
    ".nuxt",
    ".svelte-kit",
    ".turbo",
    ".parcel-cache",
    ".gradle",
    ".tox",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".direnv",
    ".dart_tool",
    "Pods",
    "DerivedData",
    "_build",
];

/// ENTRY (ignored, in DIR) is a dir a tool makes again, or a nested repo (`nested_repos` reads it).
fn made_again(dir: &Path, entry: &str) -> bool {
    entry.strip_suffix('/').is_some_and(|path| {
        BUILD_DIRS.contains(&path.rsplit('/').next().unwrap_or(path)) || dir.join(path).join(".git").exists()
    })
}

/// The largest file `same_file` compares: a larger one counts as changed.
const SAME_MAX: u64 = 1 << 20;

fn same_file(left: &Path, right: &Path) -> bool {
    let size = |path: &Path| std::fs::metadata(path).ok().map(|meta| meta.len());

    match (size(left), size(right)) {
        (Some(left_size), Some(right_size)) if left_size == right_size && left_size <= SAME_MAX => {
            std::fs::read(left).ok() == std::fs::read(right).ok()
        }
        _ => false,
    }
}

#[cfg(test)]
#[path = "archive_risks_tests.rs"]
mod tests;
