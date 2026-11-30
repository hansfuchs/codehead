//! The other worktrees of a thread (an agent's `git worktree add`, a subagent's worktree): they
//! go with its archive, unless another open thread works in them.

use super::{Path, PathBuf, current_branch, drop_worktree, git, linked_worktree, repo_of, store};

/// Drop the linked worktrees among the extra checkouts of THREAD: not its work dir, not its own
/// worktree, 0 checkout of another open thread. Uncommitted files → git stash, the branch stays;
/// a detached HEAD or a failure: the worktree stays. DONE: what happened.
pub(super) fn drop_extra_worktrees(thread: &store::Thread, done: &mut Vec<String>) {
    let real = |dir: &str| std::fs::canonicalize(dir).ok();
    let own: Vec<PathBuf> = [Some(thread.dir.as_str()), thread.worktree.as_deref()]
        .into_iter()
        .flatten()
        .filter_map(real)
        .collect();

    let others: Vec<PathBuf> = store::all()
        .into_iter()
        .filter(|other| other.id != thread.id && other.state != "archived")
        .flat_map(|other| {
            let mut dirs: Vec<String> = other.all_checkouts().into_iter().map(|checkout| checkout.dir).collect();

            dirs.extend(other.worktree.clone());
            dirs
        })
        .filter_map(|dir| real(&dir))
        .collect();

    for checkout in &thread.checkouts {
        let path = Path::new(&checkout.dir);

        let Some(canon) = real(&checkout.dir).filter(|_| path.is_dir() && linked_worktree(path)) else {
            continue;
        };

        if own.contains(&canon) {
            continue;
        }

        let name = path
            .file_name()
            .map_or_else(|| checkout.dir.clone(), |name| name.to_string_lossy().into_owned());

        if others.contains(&canon) {
            done.push(format!("worktree {name} kept: another open thread works in it"));
            continue;
        }

        match drop_extra(path) {
            Ok(branch) => done.push(format!("worktree {name} removed · branch {branch} kept")),
            Err(why) => done.push(format!("worktree {name} kept: {why}")),
        }
    }
}

/// Drop the linked worktree PATH: uncommitted files → git stash first. Ok: its branch (kept).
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
