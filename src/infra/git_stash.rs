//! The git stashes codehead makes when local changes are in its way, and their way back: a stash
//! is named by its commit (its number moves with each new one) and goes only after a clean apply.

use std::path::{Path, PathBuf};

use super::git::{self, GIT_MAX};

const NOT_LISTED: &str = "git did not list its stashes";

/// The local changes of checkout DIR (untracked files too) → a stash named MESSAGE. Ok: its
/// commit, None: 0 change git can stash (a submodule with changes in it).
pub(crate) fn push(dir: &Path, message: &str) -> Result<Option<String>, String> {
    let before = stashes(dir).ok_or(NOT_LISTED)?;

    run(dir, &["stash", "push", "--include-untracked", "-m", message])?;

    let after = stashes(dir).ok_or_else(|| format!("{NOT_LISTED}: the changes are in \"{message}\""))?;

    // the worktrees of a repo share 1 list: the new one with this name, never just the top
    Ok(after
        .into_iter()
        .find(|(commit, name)| name.ends_with(message) && !before.iter().any(|(old, _)| old == commit))
        .map(|(commit, _)| commit))
}

/// Stash COMMIT back into checkout DIR (0 tracked file changed), then dropped. Ok: its files.
/// Err: the files of DIR are as before, the untracked ones too, the stash stays.
pub(crate) fn pop(dir: &Path, commit: &str) -> Result<Vec<String>, String> {
    // explicit: the owner's git config can hide changes the way back would then undo
    let tracked = [
        "status",
        "--porcelain",
        "--untracked-files=no",
        "--ignore-submodules=dirty",
    ];
    if !git::line(dir, &tracked).is_some_and(|changed| changed.is_empty()) {
        return Err("local changes are here".into());
    }

    if !stashes(dir)
        .ok_or(NOT_LISTED)?
        .iter()
        .any(|(listed, _)| listed == commit)
    {
        return Err("the stash is gone".into());
    }

    let files = files(dir, commit);
    let absent: Vec<PathBuf> = files
        .iter()
        .map(|file| dir.join(file))
        .filter(|path| path.symlink_metadata().is_err())
        .collect();

    if run(dir, &["stash", "apply", commit]).is_err() {
        // only what the half-applied stash wrote goes: an untracked file of DIR is the owner's
        let _ = run(dir, &["reset", "--hard", "--quiet"]);

        for path in absent {
            let _ = std::fs::remove_file(path);
        }

        return Err(format!("git conflict in {}", files.join(", ")));
    }

    drop_listed(dir, commit);

    Ok(files)
}

/// Drop stash COMMIT. git drops by number only, and a push in another worktree moves the numbers:
/// checked right before the drop. One that stays is listed still, 0 loss.
fn drop_listed(dir: &Path, commit: &str) {
    for _ in 0..3 {
        let Some(at) = stashes(dir).and_then(|list| list.iter().position(|(listed, _)| listed == commit)) else {
            return;
        };

        let name = format!("stash@{{{at}}}");

        if git::line(dir, &["rev-parse", &name]).is_some_and(|found| found == commit) {
            let _ = run(dir, &["stash", "drop", &name]);

            return;
        }
    }
}

/// The files in stash COMMIT.
pub(crate) fn files(dir: &Path, commit: &str) -> Vec<String> {
    git::stdout(
        dir,
        &["stash", "show", "--include-untracked", "--name-only", "-z", commit],
    )
    .map_or_default(|names| names.split_terminator('\0').map(String::from).collect())
}

/// The stashes of DIR's repo, newest first: commit, name (`On <branch>: <message>`).
/// None: git did not list them, which is not 0 stashes.
pub(crate) fn stashes(dir: &Path) -> Option<Vec<(String, String)>> {
    git::stdout(dir, &["stash", "list", "--format=%H %gs"]).map(|list| {
        list.lines()
            .filter_map(|line| line.split_once(' '))
            .map(|(commit, name)| (commit.to_string(), name.to_string()))
            .collect()
    })
}

fn run(dir: &Path, args: &[&str]) -> Result<String, String> {
    git::finished(dir, args, &[], None, GIT_MAX)?.text("git", GIT_MAX)
}

#[cfg(test)]
#[path = "git_stash_tests.rs"]
mod tests;
