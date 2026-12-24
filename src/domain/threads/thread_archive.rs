//! Archive and unarchive of a thread.

use super::{Path, PathBuf, client, current_branch, drop_worktree, git, repo_of, repo_root, store};

/// Why an archive did not run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NotArchived {
    /// Work the archive would delete or leave unmerged, 1 line per finding. The owner confirms: `archive(id, true)`.
    Held(Vec<String>),
    Failed(String),
}

impl From<String> for NotArchived {
    fn from(error: String) -> Self {
        Self::Failed(error)
    }
}

/// Archives thread ID; uncommitted files go to a git stash. ANYWAY false: work at risk holds it, with 0 change.
pub(crate) fn archive(id: &str, anyway: bool) -> Result<String, NotArchived> {
    let thread = store::load(id).ok_or_else(|| format!("no thread {id}"))?;
    if thread.state == "archived" {
        return Ok("archived already".into());
    }

    if !thread.kids.is_empty() {
        return Err(format!("{} sub-threads run: stop them first", thread.kids.len()).into());
    }

    let worktree = thread.worktree.clone().filter(|dir| Path::new(dir).is_dir());

    // another open thread (a handoff's, one started inside) works in it: only the record goes
    let shared = worktree.as_deref().is_some_and(|dir| super::in_use(Path::new(dir), id));
    let checkout = worktree.filter(|_| !shared);

    // checks first: a refused archive leaves the thread as it was
    let branch = checkout
        .as_deref()
        .map(|dir| archive_branch(Path::new(dir)))
        .transpose()?;
    let risks = super::archive_risks::of(&thread)?;
    if !risks.is_empty() && !anyway {
        return Err(NotArchived::Held(risks));
    }

    // archived at once: every list read from now on shows it there (a failure below: back)
    store::update(&thread.id, |record| record.state = "archived".into())?;

    let mut done = Vec::new();

    if !risks.is_empty() {
        done.push(format!("confirmed: {}", risks.join(" · ")));
    }

    if shared {
        done.push("worktree kept: another open thread works in it".into());
    }

    let repo =
        repo_root(Path::new(&thread.dir)).or_else(|| checkout.as_deref().and_then(|dir| repo_of(Path::new(dir))));
    let out = drop_checkouts(
        &thread,
        checkout.as_deref().zip(branch.as_deref()),
        repo.as_deref(),
        &mut done,
    );

    save_archived_thread(&thread, branch.as_ref(), done, repo, out).map_err(NotArchived::Failed)
}

/// Ends what THREAD runs and drops its checkouts. Ok: the tip of the branch it deleted.
fn drop_checkouts(
    thread: &store::Thread,
    own: Option<(&str, &str)>,
    repo: Option<&Path>,
    done: &mut Vec<String>,
) -> Result<Option<String>, String> {
    let count = super::stop_thread(&thread.id);

    if count > 0 {
        done.push(format!("{count} background processes of its agents ended"));
    }

    // its own files are safe before anything goes: a stash that fails leaves every checkout
    if let Some((dir, branch)) = own {
        clear_own(thread, Path::new(dir), branch, done)?;
    }

    super::drop_extra_worktrees(thread, done);

    own.map_or(Ok(None), |(dir, branch)| drop_own(thread, dir, branch, repo, done))
}

/// Empties worktree PATH of THREAD: terminals, teardown, stash (named after BRANCH), the worktrees inside it.
fn clear_own(thread: &store::Thread, path: &Path, branch: &str, done: &mut Vec<String>) -> Result<(), String> {
    // a dev server in a terminal holds the folder and its port
    crate::domain::terminals::end_in(path);

    if let Some((label, ok, _)) = crate::infra::worktree_setup::run_teardown(thread) {
        done.push(format!("{label}: {}", if ok { "ran" } else { "failed" }));
    }

    let msg = format!("codehead: {branch} before archive");
    let count = super::stash_all(path, &msg)?;

    if count > 0 {
        done.push(format!("{count} uncommitted files → git stash \"{msg}\""));
    }

    super::drop_nested_worktrees(path, done)
}

/// Drops the cleared worktree DIR of THREAD and its BRANCH. Ok: the tip of the deleted branch.
fn drop_own(
    thread: &store::Thread,
    dir: &str,
    branch: &str,
    repo: Option<&Path>,
    done: &mut Vec<String>,
) -> Result<Option<String>, String> {
    let path = Path::new(dir);

    let main = repo_of(path)
        .or_else(|| repo.map(Path::to_path_buf))
        .ok_or_else(|| format!("{dir}: 0 git repo"))?;

    drop_worktree(&main, path)?;

    // the worktree was switched to another branch: that one is not the thread's to delete
    if thread
        .branch
        .as_deref()
        .is_some_and(|own| !own.is_empty() && own != branch)
    {
        done.push(format!(
            "worktree removed · branch {branch} kept: not the thread's branch"
        ));
        return Ok(None);
    }

    match super::extra_worktrees::delete_branch(&main, branch) {
        Ok(tip) => {
            done.push(format!(
                "worktree removed · branch {branch} deleted (tip {}: unarchive brings it back)",
                super::extra_worktrees::short(&tip)
            ));

            Ok(Some(tip))
        }
        Err(why) => {
            done.push(format!("worktree removed · branch {branch} kept: {why}"));

            Ok(None)
        }
    }
}

fn save_archived_thread(
    thread: &store::Thread,
    branch: Option<&String>,
    mut done: Vec<String>,
    repo: Option<PathBuf>,
    out: Result<Option<String>, String>,
) -> Result<String, String> {
    let tip = match out {
        Ok(tip) => tip,
        Err(error) => {
            let _ = store::update(&thread.id, |record| record.state.clone_from(&thread.state));

            // what went already: the lines name its stash and its branch's tip
            done.insert(0, error);

            return Err(done.join(" · "));
        }
    };

    let repo_s = repo.map(|repo| repo.display().to_string());

    store::update(&thread.id, |record| {
        record.state = "archived".into();

        // its port block goes back: a new thread gets it, never 2 threads 1 block
        record.port = None;

        if let Some(branch) = &branch {
            record.worktree = None;
            record.worktree_pending = Some((*branch).clone());
            record.setup = None;
            record.archived_tip.clone_from(&tip);
        }

        record.resume.clear();

        if record.repo.is_none() {
            record.repo = repo_s;
        }
    })?;

    done.insert(0, "archived".into());

    Ok(done.join(" · "))
}

/// The branch worktree DIR is on. Err: a detached HEAD (0 branch keeps its commits), files with conflicts.
fn archive_branch(dir: &Path) -> Result<String, String> {
    let branch = current_branch(dir);
    if branch.is_empty() {
        return Err("detached HEAD: 0 branch keeps its commits. check out a branch first".into());
    }

    // git stash refuses them, and that late the teardown already ran
    if !git(dir, &["ls-files", "--unmerged"]).1.is_empty() {
        return Err("files with conflicts: finish or abort the merge first".into());
    }

    Ok(branch)
}

/// Opens thread ID again: its host makes the worktree again, and the 1st turn waits for it.
pub(crate) fn unarchive(id: &str) -> Result<String, String> {
    let thread = reopen(id)?;
    let restored = restore_branch(&thread);

    match &thread.worktree_pending {
        Some(branch) => {
            client::ensure(&thread.id)?;

            Ok(format!(
                "unarchived{restored} · worktree on {branch}: the host makes it"
            ))
        }
        None => Ok("unarchived".into()),
    }
}

/// Sets thread ID to open. A worktree kept: a free port block again (archive gave its own back).
pub(crate) fn reopen(id: &str) -> Result<store::Thread, String> {
    let free = crate::infra::worktree_setup::free_port(&store::all());

    store::update(id, |record| {
        record.state = "open".into();

        if record.worktree.is_some() && record.port.is_none() {
            record.port = Some(free);
        }
    })
}

/// Puts the deleted branch back on `archived_tip`; the record keeps the tip while no branch holds it.
pub(crate) fn restore_branch(thread: &store::Thread) -> String {
    let (Some(branch), Some(tip)) = (&thread.worktree_pending, &thread.archived_tip) else {
        return String::new();
    };

    let Some(repo) = super::repo_of_thread_store(thread) else {
        return String::new();
    };

    let exists = git(
        &repo,
        &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{branch}")],
    )
    .0;
    let restored = !exists && git(&repo, &["branch", branch, tip]).0;
    let full = format!("refs/heads/{branch}");
    let held = exists && git(&repo, &["merge-base", "--is-ancestor", tip, &full]).0;
    if !restored && !held {
        return format!(" · branch {branch} not restored, its commits are at {tip}");
    }

    let _ = store::update(&thread.id, |record| record.archived_tip = None);

    if restored {
        format!(" · branch {branch} back on {}", super::extra_worktrees::short(tip))
    } else {
        String::new()
    }
}
