//! `> undo`: what the agents' last turn that changed files did, taken back. `edits` keeps the
//! turn's trees and each edit in it, so lines the owner saved since, or in between, stay. Where
//! that is not clear the file stays as it is and gets named. The files as they were right before
//! the undo stay in a ref (`refs/codehead/undo/<thread>`): a redo is 1 `git read-tree` away and
//! `git gc` keeps it. The agent hears of it at its next turn: the files differ from its last
//! turn's end, `edits` sends it the owner's change.

use std::path::Path;

use super::edits::{Content, Kept, LastTurn};
use crate::infra::agent_files::{read_regular, remove_inside, write_inside};
use crate::infra::git::{GIT_MAX, finished, run as git};

/// Undo the last agent turn of thread ID in DIR. `OWNER_TYPED`: the owner worked in codehead's
/// editor during that agent's turn, so a file it has no edit of can be theirs. Ok: what happened
/// (1 line).
pub(crate) fn last_turn(id: &str, dir: &Path, owner_typed: impl Fn(&str) -> bool) -> Result<String, String> {
    // git names paths from the repo's top: a thread in a subdir of it works from there
    let top = git(dir, &["rev-parse", "--show-toplevel"], None, None)?;
    let dir = Path::new(top.trim());
    let turn = super::edits::last_agent_change(id).ok_or("0 agent turn changed files in this thread yet")?;
    let now = super::edits::tree(dir).ok_or("the checkout's files: 0 tree (too many untracked files?)")?;

    keep(id, dir, &turn.agent, &now)?;

    let since = names(dir, "--diff-filter=AMDT", &turn.after, &now)?;
    let added = names(dir, "--diff-filter=A", &turn.before, &turn.after)?;
    let others = names(dir, "--diff-filter=DMT", &turn.before, &turn.after)?;
    let typed = owner_typed(&turn.agent);

    let mut back = Vec::new();
    let mut left = Vec::new();
    let total = added.len() + others.len();

    for path in added.iter().chain(&others) {
        let steps = steps_of(&turn, path);

        if !steps.is_empty() {
            let done = content_steps(dir, &steps).is_some_and(|steps| reverse(dir, path, &steps));

            left.extend((!done).then_some(path.as_str()));
        } else if typed {
            left.push(path);
        } else if since.contains(path) {
            let whole = [(in_tree(dir, &turn.before, path), in_tree(dir, &turn.after, path))];

            left.extend((!reverse(dir, path, &whole)).then_some(path.as_str()));
        } else if added.contains(path) {
            remove_inside(dir, path)?;
        } else {
            back.push(path.as_str());
        }
    }

    restore(id, dir, &turn, &back)?;

    if left.len() == total {
        return Err(format!(
            "{} changed beside {}'s edits: 0 undo (the changes view puts back lines)",
            left.join(", "),
            turn.agent
        ));
    }

    super::edits::forget_last_turn(id);

    let named = |what: &str, files: &[&str]| {
        if files.is_empty() {
            String::new()
        } else {
            format!(" · {what}: {}", files.join(", "))
        }
    };

    let more: Vec<&str> = added
        .iter()
        .chain(&others)
        .map(String::as_str)
        .filter(|path| !left.contains(path) && changed_beside(dir, &turn, path))
        .collect();

    let left = named("left as they are, your edits can be in them", &left);
    let more = named("a command's or your lines stay in", &more);

    Ok(format!(
        "{}'s last turn is undone{left}{more} · the files before: refs/codehead/undo/{id}",
        turn.agent
    ))
}

fn steps_of<'turn>(turn: &'turn LastTurn, path: &str) -> Vec<&'turn Kept> {
    turn.steps.iter().filter(|step| step.path == path).collect()
}

/// TURN's steps are not all that happened to the file PATH in it: a command wrote it too, or the owner.
fn changed_beside(dir: &Path, turn: &LastTurn, path: &str) -> bool {
    let steps = steps_of(turn, path);
    let whole = || back_from(in_tree(dir, &turn.after, path), &content_steps(dir, &steps)?);

    !steps.is_empty() && whole() != Some(in_tree(dir, &turn.before, path))
}

/// The tree NOW in thread ID's undo ref.
fn keep(id: &str, dir: &Path, agent: &str, now: &str) -> Result<(), String> {
    let message = format!("codehead undo: {agent}'s turn");

    // codehead's own ident: the ref is codehead's, and a machine with 0 git ident still undoes
    let ident = ["-c", "user.name=codehead", "-c", "user.email=codehead@localhost"];
    let commit = git(
        dir,
        &[&ident[..], &["commit-tree", now, "-m", &message]].concat(),
        None,
        None,
    )?;

    let name = format!("refs/codehead/undo/{id}");

    git(dir, &["update-ref", &name, commit.trim()], None, None).map(drop)
}

/// The paths that differ from tree BEFORE to AFTER, of the kinds in FILTER.
fn names(dir: &Path, filter: &str, before: &str, after: &str) -> Result<Vec<String>, String> {
    let args = ["diff", "--name-only", "-z", "--no-renames", filter, before, after];
    let paths = git(dir, &args, None, None)?;

    Ok(paths
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(String::from)
        .collect())
}

/// The files PATHS as they were before TURN, modes and links too.
fn restore(id: &str, dir: &Path, turn: &LastTurn, paths: &[&str]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }

    let index = crate::engine::host_temp(&format!("undo-{}-{id}", std::process::id()))?;
    let args = ["checkout-index", "-f", "-z", "--stdin"];

    // only what the turn changed: 0 rewrite (and 0 rebuild) of the files it left alone
    let restored = git(dir, &["read-tree", &turn.before], Some(&index), None)
        .and_then(|_| git(dir, &args, Some(&index), Some(paths.join("\0").as_bytes())));

    let _ = std::fs::remove_file(&index);

    restored.map(drop)
}

/// What git ARGS prints, byte by byte.
fn bytes(dir: &Path, args: &[&str]) -> Content {
    let done = finished(dir, args, &[], None, GIT_MAX).ok()?;

    done.success().then_some(done.stdout)
}

fn in_tree(dir: &Path, tree: &str, path: &str) -> Content {
    bytes(dir, &["cat-file", "--filters", &format!("{tree}:{path}")])
}

/// (before, after) of each of STEPS; None: git dropped one.
fn content_steps(dir: &Path, steps: &[&Kept]) -> Option<Vec<(Content, Content)>> {
    let content = |blob: &Option<String>| match blob {
        None => Some(None),
        Some(id) => bytes(dir, &["cat-file", "blob", id]).map(Some),
    };

    steps
        .iter()
        .map(|step| Some((content(&step.before)?, content(&step.after)?)))
        .collect()
}

/// STEPS of the file PATH taken back, the last one first; false: lines changed beside them are
/// in the way, the file stays as it is.
fn reverse(dir: &Path, path: &str, steps: &[(Content, Content)]) -> bool {
    let now = read_regular(dir, path);
    if now.is_none() && dir.join(path).symlink_metadata().is_ok() {
        return false;
    }

    match back_from(now, steps) {
        None => false,
        Some(None) => !dir.join(path).exists() || remove_inside(dir, path).is_ok(),
        Some(Some(bytes)) => write_inside(dir, path, &bytes).is_ok(),
    }
}

/// NOW without STEPS, the last one first; None: lines changed beside them are in the way.
fn back_from(now: Content, steps: &[(Content, Content)]) -> Option<Content> {
    steps
        .iter()
        .rev()
        .try_fold(now, |now, (before, after)| without(&now, before, after))
}

/// NOW without the change from BEFORE to AFTER; None: both changed the same lines.
fn without(now: &Content, before: &Content, after: &Content) -> Option<Content> {
    if now == after {
        return Some(before.clone());
    }

    if now == before {
        return Some(now.clone());
    }

    let (Some(now), Some(before), Some(after)) = (now, before, after) else {
        return None;
    };

    merge([now, after, before]).map(Some)
}

/// git's 3-way merge of [ours, base, theirs]; None: a conflict, or no text.
fn merge(sides: [&[u8]; 3]) -> Content {
    let dir = crate::engine::host_temp(&format!(
        "undo-merge-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ))
    .ok()?;

    std::fs::create_dir_all(&dir).ok()?;

    let written = ["ours", "base", "theirs"].iter().zip(sides).all(|(name, side)| {
        // host file: in codehead's own run dir, which the sandbox hides
        std::fs::write(dir.join(name), side).is_ok()
    });

    let merged = written
        .then(|| bytes(&dir, &["merge-file", "-p", "ours", "base", "theirs"]))
        .flatten();

    let _ = std::fs::remove_dir_all(&dir);

    merged
}

#[cfg(test)]
#[path = "undo_tests.rs"]
mod tests;
