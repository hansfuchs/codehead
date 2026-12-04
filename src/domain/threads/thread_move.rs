//! The owner picks another repo for a thread (the edit form): the thread moves to a new
//! worktree of it. A pick of auto, of the work dir's repo or of the repo it names already, or a
//! pick that is no git repo: the label only.

use super::{Edit, Path, PathBuf, client, git, real, repo_of, store, worktree_path};

/// The repo (main checkout) thread THREAD moves to with edit EDIT; None: 0 move.
pub(crate) fn move_target(thread: &store::Thread, edit: &Edit) -> Option<PathBuf> {
    let pick = edit.repo.as_deref().filter(|pick| !pick.is_empty())?;

    if thread.repo.as_deref() == Some(pick) {
        return None;
    }

    let target = repo_of(Path::new(pick))?;
    let here = repo_of(&thread.work_dir()).map(|repo| real(&repo.to_string_lossy()));

    (here.as_deref() != Some(real(&target.to_string_lossy()).as_str())).then_some(target)
}

/// Why thread THREAD cannot move now; None: it can.
pub(crate) fn move_refusal(thread: &store::Thread) -> Option<String> {
    let why = if thread.state == "archived" {
        "it is archived: unarchive it first"
    } else if thread.remote.is_some() {
        "it runs on a remote box"
    } else if thread.of.is_some() {
        "a sub-thread shares the checkout of its thread"
    } else if !thread.kids.is_empty() {
        "its sub-threads run in its checkout: move it after they end"
    } else if thread.worktree_pending.is_some() {
        "its worktree is in the making: move it after"
    } else {
        return None;
    };

    Some(format!("0 move: {why}"))
}

/// A branch for the thread's new worktree in REPO: `<prefix>/<slug of TITLE>` (the thread id
/// for a title of 0 letters), `-2`, `-3`, … while a branch or a worktree dir of it exists.
pub(crate) fn move_branch(repo: &Path, title: &str, id: &str) -> String {
    let name = crate::domain::notes::slug(title);

    let name = if name.is_empty() {
        crate::domain::notes::slug(id)
    } else {
        name
    };

    let base = format!("{}/{name}", crate::infra::config::prefix());

    let taken = |branch: &str| {
        worktree_path(repo, branch).exists()
            || git(
                repo,
                &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{branch}")],
            )
            .0
    };

    if !taken(&base) {
        return base;
    }

    (2..1000)
        .map(|count| format!("{base}-{count}"))
        .find(|branch| !taken(branch))
        .unwrap_or(base)
}

/// Move thread THREAD to a new worktree of REPO, named after TITLE: its host ends the idle
/// sessions, makes the worktree. Ok: the line for the owner.
pub(crate) fn move_thread(thread: &store::Thread, repo: &Path, title: &str) -> Result<String, String> {
    if let Some(why) = move_refusal(thread) {
        return Err(why);
    }

    let branch = move_branch(repo, title, &thread.id);
    let request = serde_json::json!({"op": "move", "repo": repo.display().to_string(), "branch": branch});

    client::call(&thread.id, &request)?;

    let name = repo.file_name().map_or_else(
        || repo.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );

    Ok(format!("moved to {name} · {branch}"))
}

#[cfg(test)]
#[path = "threads_move_tests.rs"]
mod tests;
