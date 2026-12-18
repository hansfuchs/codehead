//! Uncommitted files an archive took out of a thread's worktrees (git stashes, named in its
//! record): the host puts them back into the worktree it makes again.

use super::{Path, drop_worktree, store};
use crate::infra::git_stash;

/// Drop the linked worktree PATH (on BRANCH) of repo MAIN; its uncommitted files → a stash in
/// the record of thread ID, OWN: of the thread's own worktree. A failed drop: the files are back.
/// Ok: the number of files stashed.
pub(super) fn drop_stashed(id: &str, main: &Path, path: &Path, branch: &str, own: bool) -> Result<usize, String> {
    let count = crate::domain::landed::dirty_count(path);
    if count == 0 {
        return drop_worktree(main, path).map(|()| 0);
    }

    let pushed = git_stash::push(path, &format!("codehead: {branch} before archive"))
        .map_err(|error| format!("stash failed: {error}"))?;
    let Some(commit) = pushed else {
        return drop_worktree(main, path).map(|()| 0);
    };

    if let Err(error) = drop_worktree(main, path) {
        return Err(match git_stash::pop(path, &commit) {
            Ok(_) => error,
            Err(why) => format!("{error} · its files stay in git stash {commit} ({why})"),
        });
    }

    let stash = store::Stash {
        repo: main.display().to_string(),
        branch: branch.to_string(),
        commit,
        own,
    };

    store::update(id, |record| record.stashes.push(stash.clone()))
        .map_err(|error| format!("{error} · {}", kept(&stash, "its worktree is gone")))?;

    Ok(count)
}

/// What `restore` did.
#[derive(Debug, Default)]
pub(crate) struct Restored {
    /// 1 line per stash that is back.
    pub(crate) back: Vec<String>,
    /// The stashes that stay, and 1 line for each: why, how to apply it.
    pub(crate) stay: Vec<store::Stash>,
    pub(crate) stay_lines: Vec<String>,
}

/// STASHES of a thread back: its own into PATH, its new worktree (None: 0 worktree). The ones the
/// owner dropped in git are not there any more: 0 word of them.
pub(crate) fn restore(stashes: &[store::Stash], path: Option<&Path>) -> Restored {
    let mut restored = Restored::default();

    for stash in stashes.iter().filter(|stash| !dropped(stash)) {
        let result = match path.filter(|_| stash.own) {
            Some(path) => git_stash::pop(path, &stash.commit),
            None => Err("its worktree is gone".into()),
        };

        match result {
            Ok(files) => restored.back.push(format!(
                "{} back: {}",
                crate::domain::naming::counted(files.len(), "uncommitted file"),
                files.join(", ")
            )),
            Err(why) => {
                restored.stay_lines.push(kept(stash, &why));
                restored.stay.push(stash.clone());
            }
        }
    }

    restored
}

/// STASH is not in the list of its repo. A list git did not give (0 repo there, a failed call)
/// says nothing: the stash stays in the record.
fn dropped(stash: &store::Stash) -> bool {
    git_stash::stashes(Path::new(&stash.repo))
        .is_some_and(|list| !list.iter().any(|(commit, _)| *commit == stash.commit))
}

/// STASH stays (WHY): where it is.
fn kept(stash: &store::Stash, why: &str) -> String {
    format!(
        "uncommitted files of {} are still in git stash ({why}): git -C {} stash apply {}",
        stash.branch,
        stash.repo,
        super::extra_worktrees::short(&stash.commit)
    )
}

#[cfg(test)]
#[path = "thread_stashes_tests.rs"]
mod tests;
