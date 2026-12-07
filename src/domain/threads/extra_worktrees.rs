//! The other worktrees of a thread (an agent's `git worktree add`, a subagent's worktree): they
//! go with its archive, unless another open thread works in them. A worktree inside a dropped
//! worktree (`.claude/worktrees/x`) goes first: the outer drop would take its files, git would
//! keep a stale entry of it.

use super::{Path, PathBuf, current_branch, drop_worktree, git, linked_worktree, repo_of, store};

/// A linked worktree among the extra checkouts of a thread: its path, its dir name, SHARED:
/// another open thread works in it (it stays).
pub(super) struct Extra {
    pub path: PathBuf,
    pub name: String,
    pub shared: bool,
}

fn real(dir: &str) -> Option<PathBuf> {
    std::fs::canonicalize(dir).ok()
}

/// The checkouts (canonical) of the open threads other than THREAD.
pub(super) fn open_dirs_of_others(thread: &store::Thread) -> Vec<PathBuf> {
    store::all()
        .into_iter()
        .filter(|other| other.id != thread.id && other.state != "archived")
        .flat_map(|other| {
            let mut dirs: Vec<String> = other.all_checkouts().into_iter().map(|checkout| checkout.dir).collect();

            dirs.extend(other.worktree.clone());
            dirs
        })
        .filter_map(|dir| real(&dir))
        .collect()
}

/// The linked worktrees among the extra checkouts of THREAD: not its work dir, not its own
/// worktree.
pub(super) fn extras(thread: &store::Thread) -> Vec<Extra> {
    let own: Vec<PathBuf> = [Some(thread.dir.as_str()), thread.worktree.as_deref()]
        .into_iter()
        .flatten()
        .filter_map(real)
        .collect();
    let others = open_dirs_of_others(thread);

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

/// Drop the extra worktrees of THREAD (`extras`), 0 shared one. Uncommitted files → git stash,
/// the branch goes (`delete_branch`); a detached HEAD or a failure: the worktree stays. DONE: what happened.
pub(super) fn drop_extra_worktrees(thread: &store::Thread, done: &mut Vec<String>) {
    for extra in extras(thread) {
        let name = &extra.name;

        if extra.shared {
            done.push(format!("worktree {name} kept: another open thread works in it"));
            continue;
        }

        drop_nested_worktrees(&extra.path, done);

        let main = repo_of(&extra.path);

        match drop_extra(&extra.path) {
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

/// Drop the worktrees inside DIR (`nested_worktrees`): uncommitted files → git stash, the branch
/// goes (`delete_branch`). A detached one: out all the same (the archive asked first:
/// `archive_risks`).
pub(super) fn drop_nested_worktrees(dir: &Path, done: &mut Vec<String>) {
    for path in nested_worktrees(dir) {
        let name = path
            .file_name()
            .map_or_default(|name| name.to_string_lossy().into_owned());
        let main = repo_of(&path);

        let line = match drop_extra(&path) {
            Ok(branch) => drop_message(main.as_deref(), &name, &branch),
            Err(_) => drop_detached(main.as_deref(), &path, &name),
        };

        done.push(line);
    }
}

/// Drop the detached worktree PATH (NAME) of repo MAIN: its message.
fn drop_detached(main: Option<&Path>, path: &Path, name: &str) -> String {
    let out = main
        .ok_or_else(|| "0 git repo".to_string())
        .and_then(|main| drop_worktree(main, path));

    match out {
        Ok(()) => format!("worktree {name} removed (detached)"),
        Err(why) => format!("worktree {name}: {why}"),
    }
}

/// Drop the linked worktree PATH: uncommitted files → git stash first. Ok: its branch.
fn drop_extra(path: &Path) -> Result<String, String> {
    let branch = current_branch(path);

    if branch.is_empty() || branch == "(detached)" {
        return Err("detached HEAD".into());
    }

    if crate::domain::landed::dirty_count(path) > 0 {
        let msg = format!("codehead: {branch} before archive");
        let (ok, _, err) = git(path, &["stash", "push", "--include-untracked", "-m", &msg]);

        if !ok {
            return Err(format!("stash failed: {}", err.trim()));
        }
    }

    let main = repo_of(path).ok_or_else(|| "0 git repo".to_string())?;

    drop_worktree(&main, path)?;

    Ok(branch)
}

/// Delete BRANCH of repo MAIN (its worktree gone): `git branch -D`. Never the default branch,
/// never one a worktree has checked out (git refuses). Ok: the tip (short), for `archived_tip`
/// and the message.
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

/// The message of a dropped worktree NAME on BRANCH of repo MAIN: its branch deleted (the tip in
/// the message: `git branch <name> <tip>` brings it back while git has the commit), or kept.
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
