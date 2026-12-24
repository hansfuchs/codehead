use super::{FileDiff, Kind, Path, git, hooks_off, parse, patch, stash};
use crate::infra::git::OWN_DIFF;

/// `git ARGS` in DIR with STDIN as its input.
pub(crate) fn git_in(dir: &Path, args: &[&str], stdin: &str) -> Result<String, String> {
    crate::infra::git::run(dir, &[hooks_off(), args].concat(), None, Some(stdin.as_bytes()))
}

/// PATCH of PATH. Err: a byte in it is no UTF-8, git's text already lost it: the patch would write another one.
pub(crate) fn whole_text(path: &str, text: String) -> Result<String, String> {
    if text.contains('\u{FFFD}') {
        return Err(format!("{path}: its text is not UTF-8, take the whole file"));
    }

    Ok(text)
}

/// The diff of PATH in DIR from REV (None: the index) to the worktree. Outside both: a new-file diff.
pub(crate) fn file_diff(dir: &Path, rev: Option<&str>, path: &str) -> Result<String, String> {
    let in_index = git(dir, &["ls-files", "--error-unmatch", "--", path]).is_ok();
    let in_rev = rev.is_some_and(|rev| git(dir, &["cat-file", "-e", &format!("{rev}:{path}")]).is_ok());

    if in_index || in_rev {
        let mut args = vec!["diff", "-U3"];

        args.extend(OWN_DIFF);
        args.extend(rev);
        args.extend(["--", path]);
        return git(dir, &args);
    }

    // `--no-index` exits 1 on a difference: its stdout either way
    let mut args = vec!["-c", "core.quotePath=false", "diff", "--no-index"];

    args.extend(OWN_DIFF);
    args.extend(["--", "/dev/null", path]);
    let out = crate::infra::git::finished(dir, &args, &[], None, crate::infra::git::GIT_MAX)?;

    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}
/// The lines of PICK that are staged, matched by text, as a pick on the index's diff CACHED. None: 0 of them.
pub(crate) fn index_pick(diff: &str, cached: &str, pick: &patch::Pick) -> Option<patch::Pick> {
    let (Some(worktree), Some(ix)) = (parse(diff).into_iter().next(), parse(cached).into_iter().next()) else {
        return None;
    };

    if pick.all {
        return Some(patch::Pick {
            all: true,
            ..Default::default()
        });
    }

    let in_worktree = changes(&worktree);
    let mut out = patch::Pick::default();
    let mut from = 0;

    // both diffs start at the same commit: a staged change is the next one with its text, at its place in the commit
    for staged in changes(&ix) {
        let rest = &in_worktree[from..];
        let same = |change: &Change| change.add == staged.add && change.text == staged.text;
        let Some(offset) = rest
            .iter()
            .position(|change| same(change) && change.old == staged.old)
            .or_else(|| rest.iter().position(same))
        else {
            continue;
        };

        let change = &rest[offset];

        from += offset + 1;

        if change.add && pick.adds.contains(&change.new) {
            out.adds.insert(staged.new);
        } else if !change.add && pick.dels.contains(&(change.new, change.text.clone())) {
            out.dels.insert((staged.new, staged.text));
        }
    }

    (!out.is_empty()).then_some(out)
}

/// A changed line, numbered as `pick_of` does: the new-side line at it, and the old-side one.
struct Change {
    add: bool,
    old: u32,
    new: u32,
    text: String,
}

fn changes(file: &FileDiff) -> Vec<Change> {
    file.hunks.iter().flat_map(hunk_changes).collect()
}

fn hunk_changes(hunk: &super::Hunk) -> Vec<Change> {
    let (mut old, mut new) = (hunk.old, hunk.new);
    let mut list = Vec::new();

    for line in &hunk.lines {
        if line.kind != Kind::Ctx {
            list.push(Change {
                add: line.kind == Kind::Add,
                old,
                new,
                text: line.text.clone(),
            });
        }

        old += u32::from(line.kind != Kind::Add);
        new += u32::from(line.kind != Kind::Del);
    }

    list
}
/// Stash ITEMS of DIR in THREAD's stash. A failed item stops the rest, 0 line is lost. Ok: the entries' count.
pub(crate) fn stash_items(
    dir: &Path,
    thread: &str,
    rev: &str,
    items: &[(String, String, patch::Pick)],
) -> Result<usize, String> {
    let mut count = 0;
    let mut failed = None;

    for (path, lines, pick) in items {
        let entry = stash::Entry {
            id: format!("{}{count}", stash::new_id()),
            path: path.clone(),
            lines: lines.clone(),
            ts: crate::engine::now_ms(),
            ..Default::default()
        };

        match stash_one(dir, thread, rev, (entry, pick)) {
            Ok(true) => count += 1,
            Ok(false) => {}
            Err(error) => {
                failed = Some(error);
                break;
            }
        }
    }

    match failed {
        Some(error) if count > 0 => Err(format!("{count} stashed, then {error}")),
        Some(error) => Err(error),
        None if count == 0 => Err("0 changes to stash".into()),
        None => Ok(count),
    }
}

/// PICK of ENTRY's path out of DIR's worktree and index. Ok(false): 0 such part. Err: 0 line moved.
fn stash_one(
    dir: &Path,
    thread: &str,
    rev: &str,
    (mut entry, pick): (stash::Entry, &patch::Pick),
) -> Result<bool, String> {
    let path = entry.path.clone();
    let path = path.as_str();
    let diff = file_diff(dir, Some(rev), path)?;
    let Some(reverse_patch) = patch::pick(&diff, pick, patch::Dir::Reverse) else {
        return Ok(false);
    };

    let reverse_patch = whole_text(path, reverse_patch)?;

    // staged too: out of the index; its line numbers can differ, so the picks are matched on its own diff
    let mut args = vec!["diff", "--cached", "-U3"];

    args.extend(OWN_DIFF);
    args.extend([rev, "--", path]);

    let cached = git(dir, &args).unwrap_or_default();
    let staged = index_pick(&diff, &cached, pick)
        .and_then(|staged_pick| patch::pick(&cached, &staged_pick, patch::Dir::Reverse));

    git_in(dir, &["apply", "-R", "--check", "-"], &reverse_patch).map_err(|error| format!("{path}: {error}"))?;

    if let Some(staged_patch) = &staged {
        git_in(dir, &["apply", "-R", "--cached", "--check", "-"], staged_patch)
            .map_err(|error| format!("{path} (index): {error}"))?;
    }

    // the record first: a full disk or a crash after the lines left would lose them
    entry.agent = crate::engine::edits::writer(thread, dir, path);
    entry.patch.clone_from(&reverse_patch);
    let id = entry.id.clone();

    stash::update(thread, |all| {
        all.push(entry);
        Ok(())
    })?;

    if let Err(error) = git_in(dir, &["apply", "-R", "-"], &reverse_patch) {
        let _ = stash::restored(thread, &id);

        return Err(format!("{path}: {error}"));
    }

    // a change between the 2 calls leaves the index part staged: 0 line lost, the index still holds it
    if let Some(staged_patch) = staged {
        let _ = git_in(dir, &["apply", "-R", "--cached", "-"], &staged_patch);
    }

    Ok(true)
}
