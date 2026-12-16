//! What an archive puts at risk. The archive deletes the files of the worktrees it drops; a git
//! stash keeps their uncommitted files, their branches go (the tips in the thread record). 0 copy elsewhere: a submodule's work
//! (its git dir sits in the worktree's admin dir), a nested repo, ignored files, commits on 0
//! branch. Commits not in the base yet: 1 line too, the owner decides.

use std::collections::HashMap;

use super::{Path, PathBuf, current_branch, git, repo_of, store};
use crate::domain::landed::{self, Land, PrSeen};
use crate::domain::naming::counted;

/// What an archive of THREAD would delete or leave unmerged: 1 line per finding, empty: 0 risk.
/// Err: the archive must not run (a worktree inside it is another open thread's).
pub(crate) fn of(thread: &store::Thread) -> Result<Vec<String>, String> {
    let prs = landed::prs_of(&thread.id);
    let others = super::extra_worktrees::open_dirs_of_others(thread);
    let mut lines = Vec::new();

    for (dir, label) in dropped(thread) {
        let nested = super::extra_worktrees::nested_worktrees(&dir);
        if let Some(shared) = nested.iter().find(|path| others.contains(path)) {
            return Err(format!("{}: another open thread works in it", name(shared)));
        }

        for path in &nested {
            lines.extend(nested_worktree(path, &prs).map(|line| format!("worktree {}: {line}", name(path))));
        }

        let risks = checkout(&dir, &nested, &prs);

        lines.extend(risks.into_iter().map(|line| match &label {
            Some(label) => format!("worktree {label}: {line}"),
            None => line,
        }));
    }

    Ok(lines)
}

/// The checkouts an archive of THREAD drops: its linked worktree (label None), its extra
/// worktrees 0 other open thread works in (label: the dir name).
fn dropped(thread: &store::Thread) -> Vec<(PathBuf, Option<String>)> {
    let own = thread
        .worktree
        .as_deref()
        .map(Path::new)
        .filter(|dir| dir.is_dir() && super::linked_worktree(dir))
        .and_then(|dir| std::fs::canonicalize(dir).ok())
        .map(|dir| (dir, None));

    own.into_iter()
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

/// The risks of checkout DIR (NESTED: its nested worktrees, `of` reads them).
fn checkout(dir: &Path, nested: &[PathBuf], prs: &[PrSeen]) -> Vec<String> {
    let mut lines: Vec<String> = unmerged(dir, prs).into_iter().collect();

    lines.extend(submodules(dir));
    lines.extend(nested_repos(dir, nested));
    lines.extend(ignored_files(dir));
    lines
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

/// The work of checkout DIR git keeps 0 copy of: N uncommitted files, M commits LOCAL counts
/// (`git rev-list` args). None: 0 work.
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

/// A nested worktree PATH: on a branch, the drop stashes its files (its unmerged commits: 1
/// line); detached, its files and its commits on 0 branch go.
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
        .filter_map(|line| line.get(1..)?.split_whitespace().nth(1))
        .filter_map(|path| {
            let line = work(&dir.join(path), &["HEAD", "--branches", "--not", "--remotes"])?;

            Some(format!("submodule {path}: {line}"))
        })
        .collect()
}

/// The git repos inside DIR (an agent's clone; NESTED: the repo's own worktrees, `of` reads
/// them): uncommitted files, commits on 0 remote. `git ls-files --others` stops at each: `dir/`.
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

/// Ignored files of DIR (0 dir: a build output, `node_modules`): 0 stash keeps them. 0 file the
/// same as in the main checkout (the worktree setup's copies of `.env*`), 0 OS / editor files.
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
        .filter(|entry| !entry.is_empty() && !entry.ends_with('/'))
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
