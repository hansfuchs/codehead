//! Archive and unarchive of a thread.

use super::{Path, PathBuf, client, current_branch, git, repo_of, repo_root, store};

/// Why an archive did not run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NotArchived {
    /// Work the archive would delete or leave unmerged (`archive_risks`): 1 line per finding.
    /// The owner confirms: `archive(id, true)`.
    Held(Vec<String>),
    Failed(String),
}

impl From<String> for NotArchived {
    fn from(error: String) -> Self {
        Self::Failed(error)
    }
}

/// Archive thread ID: its host stops; a linked worktree goes (the teardown script first,
/// uncommitted files → git stash), its branch goes (its tip in `archived_tip`, its name in
/// `worktree_pending`): an unarchive makes the branch and the worktree again. The linked worktrees of its other checkouts go
/// too (`drop_extra_worktrees`), the worktrees inside a dropped one first. In place: the thread
/// only. ANYWAY false: work the archive would delete or leave unmerged (`archive_risks`) holds
/// it (`NotArchived::Held`), 0 change. Ok: what happened.
pub(crate) fn archive(id: &str, anyway: bool) -> Result<String, NotArchived> {
    let thread = store::load(id).ok_or_else(|| format!("no thread {id}"))?;
    if thread.state == "archived" {
        return Ok("archived already".into());
    }

    if !thread.kids.is_empty() {
        return Err(format!("{} sub-threads run: stop them first", thread.kids.len()).into());
    }

    let checkout = thread.worktree.clone().filter(|dir| Path::new(dir).is_dir());

    // checks first: a refused archive leaves the thread as it was
    let branch = checkout
        .as_deref()
        .map(|dir| archive_branch(&thread, dir))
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

/// End what THREAD runs, drop its checkouts: the extra ones, then OWN (its worktree dir, its
/// branch). REPO: the main checkout. DONE: what happened. Ok: the tip of the branch it deleted.
fn drop_checkouts(
    thread: &store::Thread,
    own: Option<(&str, &str)>,
    repo: Option<&Path>,
    done: &mut Vec<String>,
) -> Result<Option<String>, String> {
    if client::alive(&thread.id) {
        let _ = client::send_within(
            &thread.id,
            &serde_json::json!({"op": "stop"}),
            std::time::Duration::from_secs(3),
        );
    }

    // what its agents left running (a dev server, a watcher): it ends with the thread
    let count = super::drop_leftovers(&thread.id);

    if count > 0 {
        done.push(format!("{count} background processes of its agents ended"));
    }

    super::drop_extra_worktrees(thread, done);

    own.map_or(Ok(None), |(dir, branch)| drop_own(thread, dir, branch, repo, done))
}

/// Drop worktree DIR of THREAD (teardown, nested worktrees, stash), delete its BRANCH. Ok: the
/// tip of the deleted branch.
fn drop_own(
    thread: &store::Thread,
    dir: &str,
    branch: &str,
    repo: Option<&Path>,
    done: &mut Vec<String>,
) -> Result<Option<String>, String> {
    let path = Path::new(dir);

    if let Some((label, ok, _)) = crate::infra::worktree_setup::run_teardown(thread) {
        done.push(format!("{label}: {}", if ok { "ran" } else { "failed" }));
    }

    super::extra_worktrees::drop_nested_worktrees(&thread.id, path, done);
    let main = repo_of(path)
        .or_else(|| repo.map(Path::to_path_buf))
        .ok_or_else(|| format!("{dir}: 0 git repo"))?;

    let stashed = super::thread_stashes::drop_stashed(&thread.id, &main, path, branch, true)?;

    if stashed > 0 {
        done.push(format!(
            "{} → git stash (unarchive puts them back)",
            crate::domain::naming::counted(stashed, "uncommitted file")
        ));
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

            return Err(error);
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

/// The branch of THREAD's worktree DIR. Err: a detached HEAD (0 branch keeps its commits).
fn archive_branch(thread: &store::Thread, dir: &str) -> Result<String, String> {
    let branch = thread
        .branch
        .clone()
        .filter(|branch| !branch.is_empty())
        .unwrap_or_else(|| current_branch(Path::new(dir)));
    if branch.is_empty() || branch == "(detached)" {
        return Err("detached HEAD: 0 branch keeps its commits. check out a branch first".into());
    }

    Ok(branch)
}

/// Thread ID back from the archive: open; its host starts and makes the worktree again (its
/// branch), the 1st turn waits for it.
pub(crate) fn unarchive(id: &str) -> Result<String, String> {
    let free = crate::infra::worktree_setup::free_port(&store::all());

    let thread = store::update(id, |record| {
        if record.state == "archived" {
            record.state = "open".into();
        }

        // a worktree kept: a free port block again (archive gave its own back)
        if record.worktree.is_some() && record.port.is_none() {
            record.port = Some(free);
        }
    })?;

    let restored = restore_branch(&thread);
    let pending = thread.worktree_pending.is_some();

    // the host puts the thread's own files back, 0 one the files of its extra worktrees
    let (own, stay): (Vec<store::Stash>, Vec<store::Stash>) =
        thread.stashes.iter().cloned().partition(|stash| stash.own && pending);
    let stay_lines = super::restore_stashes(&stay, None).stay_lines;
    let mut said = vec![format!("unarchived{restored}")];

    if let Some(branch) = &thread.worktree_pending {
        client::ensure(&thread.id).map_err(|error| {
            std::iter::once(error)
                .chain(stay_lines.iter().cloned())
                .collect::<Vec<_>>()
                .join(" · ")
        })?;

        let files = if own.is_empty() {
            ""
        } else {
            ", then its uncommitted files go back"
        };

        said.push(format!("worktree on {branch}: the host makes it{files}"));
    }

    said.extend(stay_lines);

    Ok(said.join(" · "))
}

/// The branch the archive of THREAD deleted: back on its tip (`archived_tip`), while git has the
/// commit and 0 branch of that name exists. The message part (empty: 0 change).
fn restore_branch(thread: &store::Thread) -> String {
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

    let _ = store::update(&thread.id, |record| record.archived_tip = None);

    if restored {
        format!(" · branch {branch} back on {}", super::extra_worktrees::short(tip))
    } else {
        String::new()
    }
}
