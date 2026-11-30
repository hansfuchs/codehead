//! `> undo`: the files of a thread's checkout back as they were before the agents' last turn
//! that changed them (`edits` keeps each turn's trees). Only while the files are still as that
//! turn left them; the turn's state stays in a ref (`refs/codehead/undo/<thread>`), so a redo
//! is 1 `git read-tree` away and `git gc` keeps it. The agent hears of it at its next turn: the
//! files differ from its last turn's end, `edits` sends it the owner's change.

use std::path::Path;

use crate::infra::git::run as git;

/// Undo the last agent turn of thread ID in DIR. Ok: what happened (1 line).
pub(crate) fn last_turn(id: &str, dir: &Path) -> Result<String, String> {
    // git names paths from the repo's top: a thread in a subdir of it works from there
    let top = git(dir, &["rev-parse", "--show-toplevel"], None, None)?;
    let dir = Path::new(top.trim());
    let (agent, before, after) =
        super::edits::last_agent_change(id).ok_or("0 agent turn changed files in this thread yet")?;
    let now = super::edits::tree(dir).ok_or("the checkout's files: 0 tree (too many untracked files?)")?;

    if now != after {
        return Err(format!(
            "the files changed since {agent}'s last turn: 0 undo (the changes view puts back lines)"
        ));
    }

    // codehead's own ident: the ref is codehead's, and a machine with 0 git ident still undoes
    let keep = git(
        dir,
        &[
            "-c",
            "user.name=codehead",
            "-c",
            "user.email=codehead@localhost",
            "commit-tree",
            &after,
            "-m",
            &format!("codehead undo: {agent}'s turn"),
        ],
        None,
        None,
    )?;

    git(
        dir,
        &["update-ref", &format!("refs/codehead/undo/{id}"), keep.trim()],
        None,
        None,
    )?;

    let changed = |filter: &str| {
        git(
            dir,
            &["diff", "--name-only", "-z", "--no-renames", filter, &before, &after],
            None,
            None,
        )
    };

    let added = changed("--diff-filter=A")?;

    // only what the turn changed: 0 rewrite (and 0 rebuild) of the files it left alone
    let back = changed("--diff-filter=DMT")?;
    let index = crate::engine::host_temp(&format!("undo-{}-{id}", std::process::id()))?;

    let restored = git(dir, &["read-tree", &before], Some(&index), None).and_then(|_| {
        git(
            dir,
            &["checkout-index", "-f", "-z", "--stdin"],
            Some(&index),
            Some(back.as_bytes()),
        )
    });

    let _ = std::fs::remove_file(&index);

    restored?;

    for path in added.split('\0').filter(|path| !path.is_empty()) {
        let _ = std::fs::remove_file(dir.join(path));
    }

    Ok(format!(
        "files back as before {agent}'s last turn · its state: refs/codehead/undo/{id}"
    ))
}

#[cfg(test)]
#[path = "undo_tests.rs"]
mod tests;
