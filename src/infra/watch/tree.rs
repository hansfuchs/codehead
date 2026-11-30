//! The watches of a git work tree: 1 per dir that git does not ignore. A recursive watch puts 1
//! on each dir of `target`, `node_modules`, `dist` too (70k watches for 30 checkouts), and the
//! kernel limit (`max_user_watches`) is shared with every other app of the user.

use super::{Class, HashSet, Path, PathBuf, Watch};

/// The dirs of 1 work tree that get a watch, at most: a tree with more dirs is cut (traced).
pub(super) const MAX_TREE_DIRS: usize = 20_000;

/// 1 watch per dir: inotify only. `FSEvents` watches a whole tree at the cost of 1 root, and
/// each root of a stream holds 1+ fd (`WatchRoot`): 5 trees of 20k dirs once held 200k fds,
/// over 4096 roots the stream does not start, at the fd limit `FSEventStreamCreate` closes fd 0
/// (the tty). The ignore check filters the events of ignored dirs and nested repos.
pub(super) const PER_DIR: bool = cfg!(not(target_os = "macos"));

/// The ignore check of a batch: (work tree, relative paths) → the ignored ones.
pub(super) type Check<'check> = dyn FnMut(&Path, &[PathBuf]) -> HashSet<PathBuf> + 'check;

/// The dirs of work tree WORK from REL down ("": the whole tree), relative to WORK: 0 ignored
/// dir, 0 `.git`, 0 nested repo or worktree, 0 link. Their verdicts go into WATCH's ignore cache.
pub(super) fn tree_dirs(watch: &mut Watch, work: &Path, rel: &Path, check: &mut Check<'_>) -> Vec<PathBuf> {
    let mut kept = Vec::new();
    let mut level = vec![rel.to_path_buf()];

    while !level.is_empty() && kept.len() < MAX_TREE_DIRS {
        let children: Vec<PathBuf> = level.iter().flat_map(|dir| child_dirs(work, dir)).collect();

        kept.append(&mut level);

        if children.is_empty() {
            break;
        }

        let ignored = check(work, &children);
        let verdicts = watch.ignores.entry(work.to_path_buf()).or_default();

        for child in &children {
            verdicts.insert(child.clone(), ignored.contains(child));
        }

        level = children.into_iter().filter(|child| !ignored.contains(child)).collect();
    }

    if kept.len() >= MAX_TREE_DIRS {
        crate::engine::trace(&format!(
            "watch: {} over {MAX_TREE_DIRS} dirs, the rest unwatched",
            work.display()
        ));
        kept.truncate(MAX_TREE_DIRS);
    }

    kept
}

/// The subdirs of REL in WORK, relative to WORK: 0 link, 0 `.git`, 0 dir with its own `.git`.
fn child_dirs(work: &Path, rel: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(work.join(rel)) else {
        return Vec::new();
    };

    entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter(|entry| entry.file_name() != ".git" && !entry.path().join(".git").exists())
        .map(|entry| rel.join(entry.file_name()))
        .collect()
}

/// The watch ops of git work tree WORK: 1 non-recursive watch per dir. Its dirs → WATCH.
pub(super) fn watch_tree(watch: &mut Watch, work: &Path, check: &mut Check<'_>) -> Vec<notify::PathOp> {
    let dirs: HashSet<PathBuf> = tree_dirs(watch, work, Path::new(""), check)
        .into_iter()
        .map(|rel| work.join(rel))
        .collect();
    let ops = dirs
        .iter()
        .map(|dir| notify::PathOp::watch_non_recursive(dir.clone()))
        .collect();

    watch.trees.insert(work.to_path_buf(), dirs);
    ops
}

/// The unwatch ops of git work tree WORK (None: WORK is no tree, 1 root watch). A dir renamed
/// away: 0 op, its watch moved with its inode to the new path.
pub(super) fn unwatch_tree(watch: &mut Watch, work: &Path) -> Option<Vec<notify::PathOp>> {
    let dirs = watch.trees.remove(work)?;

    Some(
        dirs.into_iter()
            .filter(|dir| dir.is_dir())
            .map(notify::PathOp::unwatch)
            .collect(),
    )
}

/// The watch ops of the dirs in CAME (created, renamed here) of a watched tree that git does not
/// ignore, with their subdirs (`mkdir -p a/b/c`: 1 event for `a`).
pub(super) fn watch_came(watch: &mut Watch, came: &[PathBuf], check: &mut Check<'_>) -> Vec<notify::PathOp> {
    let mut ops = Vec::new();

    for path in came {
        let Class::Work(work, rel) = watch.classify(path) else {
            continue;
        };

        // a path of a known dir again: a dir removed and made again (a branch switch), 1 new inode
        // → its watch again
        let no_tree = !watch.trees.contains_key(&work);
        let real_dir = std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir());

        if no_tree || !real_dir || path.join(".git").exists() || ignored(watch, &work, &rel, check) {
            continue;
        }

        let dirs: Vec<PathBuf> = tree_dirs(watch, &work, &rel, check)
            .into_iter()
            .map(|dir| work.join(dir))
            .collect();
        let tree = watch.trees.entry(work).or_default();
        let room = MAX_TREE_DIRS.saturating_sub(tree.len());
        let (known, new): (Vec<PathBuf>, Vec<PathBuf>) = dirs.into_iter().partition(|dir| tree.contains(dir));

        for dir in known.into_iter().chain(new.into_iter().take(room)) {
            ops.push(notify::PathOp::watch_non_recursive(dir.clone()));
            tree.insert(dir);
        }
    }

    ops
}

/// The ops after a `.gitignore` in PATHS changed: its tree walked again, dirs git ignores now
/// unwatched, dirs git ignored before watched.
pub(super) fn retree_ops(watch: &mut Watch, paths: &[PathBuf], check: &mut Check<'_>) -> Vec<notify::PathOp> {
    let works: HashSet<PathBuf> = paths
        .iter()
        .filter(|path| path.file_name().is_some_and(|name| name == ".gitignore"))
        .filter_map(|path| match watch.classify(path) {
            Class::Work(work, _) => Some(work),
            _ => None,
        })
        .filter(|work| watch.trees.contains_key(work))
        .collect();

    works.into_iter().flat_map(|work| retree(watch, &work, check)).collect()
}

fn retree(watch: &mut Watch, work: &Path, check: &mut Check<'_>) -> Vec<notify::PathOp> {
    let old = watch.trees.remove(work).unwrap_or_default();

    watch.ignores.remove(work);

    let new: HashSet<PathBuf> = tree_dirs(watch, work, Path::new(""), check)
        .into_iter()
        .map(|rel| work.join(rel))
        .collect();

    // a dir gone: the kernel dropped its watch
    let gone = old
        .difference(&new)
        .filter(|dir| dir.is_dir())
        .map(|dir| notify::PathOp::unwatch(dir.clone()));
    let came = new
        .difference(&old)
        .map(|dir| notify::PathOp::watch_non_recursive(dir.clone()));
    let ops = gone.chain(came).collect();

    watch.trees.insert(work.to_path_buf(), new);

    ops
}

/// REL in WORK is ignored (itself or a dir above): the cache, else 1 check of its unknown dirs.
fn ignored(watch: &mut Watch, work: &Path, rel: &Path, check: &mut Check<'_>) -> bool {
    if let Some(verdict) = watch.verdict(work, rel) {
        return verdict;
    }

    let ask = super::unknown_ancestors(watch, work, &[rel.to_path_buf()]);
    let skipped = check(work, &ask);
    let verdicts = watch.ignores.entry(work.to_path_buf()).or_default();

    for dir in ask {
        let skip = skipped.contains(&dir);

        verdicts.insert(dir, skip);
    }

    watch.verdict(work, rel) == Some(true)
}

/// Apply OPS: an op that fails (a dir gone before its watch) is traced and skipped, the rest
/// still apply.
pub(super) fn apply(watcher: &mut notify::RecommendedWatcher, ops: Vec<notify::PathOp>) {
    use notify::Watcher;

    let mut ops = ops;

    while !ops.is_empty() {
        let Err(error) = watcher.update_paths(std::mem::take(&mut ops)) else {
            return;
        };

        crate::engine::trace(&format!("watch: {}", error.source));
        ops = error.remaining;
    }
}

#[cfg(test)]
#[path = "watch_tree_tests.rs"]
mod tests;
