//! The other worktrees of a thread: they go with its archive, unless another open thread works in them.

use super::{Path, PathBuf, current_branch, drop_worktree, git, linked_worktree, repo_of, store};

/// A linked worktree among the extra checkouts of a thread. SHARED: another open thread works in it, it stays.
pub(super) struct Extra {
    pub path: PathBuf,
    pub name: String,
    pub shared: bool,
}

fn real(dir: &str) -> Option<PathBuf> {
    std::fs::canonicalize(dir).ok()
}

/// The checkouts (canonical top dirs) of the open threads other than ID and its own sub-threads.
pub(super) fn open_dirs_of_others(id: &str) -> Vec<PathBuf> {
    store::all()
        .into_iter()
        .filter(|other| other.id != id && other.of.as_deref() != Some(id) && other.state != "archived")
        .flat_map(|other| {
            let mut dirs: Vec<String> = other.all_checkouts().into_iter().map(|checkout| checkout.dir).collect();

            dirs.extend(other.worktree.clone());
            dirs
        })
        .filter_map(|dir| {
            let top = super::toplevel(Path::new(&dir)).unwrap_or_else(|| PathBuf::from(&dir));

            std::fs::canonicalize(top).ok()
        })
        .collect()
}

/// An open thread other than ID works in checkout DIR.
pub(crate) fn in_use(dir: &Path, id: &str) -> bool {
    std::fs::canonicalize(dir).is_ok_and(|dir| open_dirs_of_others(id).contains(&dir))
}

/// The linked worktrees among the extra checkouts of THREAD: not its work dir, not its own worktree.
pub(super) fn extras(thread: &store::Thread) -> Vec<Extra> {
    let own: Vec<PathBuf> = [Some(thread.dir.as_str()), thread.worktree.as_deref()]
        .into_iter()
        .flatten()
        .filter_map(real)
        .collect();
    let others = open_dirs_of_others(&thread.id);

    thread
        .checkouts
        .iter()
        .filter_map(|checkout| {
            let path = Path::new(&checkout.dir);
            let canon = real(&checkout.dir).filter(|_| path.is_dir() && linked_worktree(path))?;
            let name = path
                .file_name()
                .map_or_else(|| checkout.dir.clone(), |name| name.to_string_lossy().into_owned());

            (!own.contains(&canon)).then(|| Extra {
                shared: others.contains(&canon),
                path: canon,
                name,
            })
        })
        .collect()
}

/// Drops the unshared extra worktrees, uncommitted files to a git stash. A detached HEAD or a failure: it stays.
pub(super) fn drop_extra_worktrees(thread: &store::Thread, done: &mut Vec<String>) {
    for extra in extras(thread) {
        let name = &extra.name;

        if extra.shared {
            done.push(format!("worktree {name} kept: another open thread works in it"));
            continue;
        }

        let main = repo_of(&extra.path);

        // detached: it stays, and so do the worktrees in it
        let dropped = branch_of(&extra.path)
            .and_then(|_| drop_nested_worktrees(&extra.path, done))
            .and_then(|()| drop_extra(&extra.path));

        match dropped {
            Ok(branch) => done.push(drop_message(main.as_deref(), name, &branch)),
            Err(why) => done.push(format!("worktree {name} kept: {why}")),
        }
    }
}

/// The linked worktrees (canonical) of DIR's repo that sit inside DIR.
pub(super) fn nested_worktrees(dir: &Path) -> Vec<PathBuf> {
    let Some(outer) = std::fs::canonicalize(dir).ok() else {
        return Vec::new();
    };

    git(dir, &["worktree", "list", "--porcelain"])
        .1
        .lines()
        .filter_map(|line| line.strip_prefix("worktree "))
        .filter_map(|path| std::fs::canonicalize(path).ok())
        .filter(|path| path != &outer && path.starts_with(&outer))
        .collect()
}

/// Drops the worktrees inside DIR, uncommitted files to a git stash; detached ones too, as the archive asked first.
/// Err: one of them stays, so DIR must stay too.
pub(crate) fn drop_nested_worktrees(dir: &Path, done: &mut Vec<String>) -> Result<(), String> {
    for path in nested_worktrees(dir) {
        let name = path
            .file_name()
            .map_or_default(|name| name.to_string_lossy().into_owned());
        let main = repo_of(&path);

        // an empty branch also means git could not tell: only a readable HEAD is a detached one
        let detached = current_branch(&path).is_empty() && git(&path, &["rev-parse", "--verify", "HEAD"]).0;

        let line = if detached {
            drop_detached(main.as_deref(), &path, &name)
        } else {
            drop_extra(&path).map(|branch| drop_message(main.as_deref(), &name, &branch))
        };

        done.push(line.map_err(|why| format!("worktree {name}: {why}"))?);
    }

    Ok(())
}

/// Drop the detached worktree PATH (NAME) of repo MAIN: its message.
fn drop_detached(main: Option<&Path>, path: &Path, name: &str) -> Result<String, String> {
    drop_worktree(main.ok_or("0 git repo")?, path)?;

    Ok(format!("worktree {name} removed (detached)"))
}

/// The branch checkout PATH is on. Err: a detached HEAD.
fn branch_of(path: &Path) -> Result<String, String> {
    let branch = current_branch(path);

    if branch.is_empty() {
        Err("detached HEAD".into())
    } else {
        Ok(branch)
    }
}

/// The uncommitted files of checkout PATH → git stash MSG. Ok: their count. Err: they are still there.
pub(crate) fn stash_all(path: &Path, msg: &str) -> Result<usize, String> {
    let count = crate::domain::landed::status_entries(path)?.len();
    if count == 0 {
        return Ok(0);
    }

    let (ok, _, err) = git(path, &["stash", "push", "--include-untracked", "-m", msg]);

    if ok {
        Ok(count)
    } else {
        Err(format!("stash failed: {}", err.trim()))
    }
}

/// Drop the linked worktree PATH: uncommitted files → git stash first. Ok: its branch.
fn drop_extra(path: &Path) -> Result<String, String> {
    let branch = branch_of(path)?;

    stash_all(path, &format!("codehead: {branch} before archive"))?;

    let main = repo_of(path).ok_or_else(|| "0 git repo".to_string())?;

    drop_worktree(&main, path)?;

    Ok(branch)
}

/// Deletes BRANCH of repo MAIN, never the default or a checked out one. Ok: its short tip, for `archived_tip`.
pub(super) fn delete_branch(main: &Path, branch: &str) -> Result<String, String> {
    let default = crate::domain::landed::default_branch(main);
    if branch == "main" || branch == "master" || default.as_deref() == Some(branch) {
        return Err("the default branch".into());
    }

    let tip = git(
        main,
        &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{branch}")],
    )
    .1
    .trim()
    .to_string();
    if tip.is_empty() {
        return Err("0 such branch".into());
    }

    let (ok, _, err) = git(main, &["branch", "-D", branch]);

    if ok { Ok(tip) } else { Err(err.trim().to_string()) }
}

/// The message of a dropped worktree. It names the tip of a deleted branch, so `git branch` can bring it back.
fn drop_message(main: Option<&Path>, name: &str, branch: &str) -> String {
    match main.map(|main| delete_branch(main, branch)) {
        Some(Ok(tip)) => format!(
            "worktree {name} removed · branch {branch} deleted (tip {})",
            short(&tip)
        ),
        Some(Err(why)) => format!("worktree {name} removed · branch {branch} kept: {why}"),
        None => format!("worktree {name} removed · branch {branch} kept"),
    }
}

pub(super) fn short(tip: &str) -> &str {
    tip.get(..12).unwrap_or(tip)
}
