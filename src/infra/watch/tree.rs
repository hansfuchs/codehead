//! The watches of a git work tree: 1 per dir git does not ignore, as all apps share the kernel's watch limit.

use super::{Class, HashSet, Path, PathBuf, Watch};

/// The dirs of 1 work tree that get a watch, at most: a tree with more dirs is cut (traced).
pub(super) const MAX_TREE_DIRS: usize = 20_000;

/// inotify only: `FSEvents` watches a tree with 1 root, and too many roots use up the fds.
pub(super) const PER_DIR: bool = cfg!(not(target_os = "macos"));

/// The ignore check of a batch: (work tree, relative paths) → the ignored ones.
pub(super) type Check<'check> = dyn FnMut(&Path, &[PathBuf]) -> HashSet<PathBuf> + 'check;

/// The dirs of WORK from REL down, without ignored dirs, `.git` and links. Of a nested repo only its top: there its
/// `.git` can go away. Verdicts go into the cache.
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
            verdicts.insert(child.clone(), ignored.contains(child) || nested(work, child));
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

/// REL in WORK is a repo or worktree of its own.
fn nested(work: &Path, rel: &Path) -> bool {
    !rel.as_os_str().is_empty() && work.join(rel).join(".git").exists()
}

/// The subdirs of REL in WORK, relative to WORK: 0 link, 0 `.git`, 0 dir of a nested repo.
fn child_dirs(work: &Path, rel: &Path) -> Vec<PathBuf> {
    if nested(work, rel) {
        return Vec::new();
    }

    let Ok(entries) = std::fs::read_dir(work.join(rel)) else {
        return Vec::new();
    };

    entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter(|entry| entry.file_name() != ".git")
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

/// The unwatch ops of WORK, None: no tree. A dir renamed away needs 0 op: its watch moved with its inode.
pub(super) fn unwatch_tree(watch: &mut Watch, work: &Path) -> Option<Vec<notify::PathOp>> {
    let dirs = watch.trees.remove(work)?;

    Some(
        dirs.into_iter()
            .filter(|dir| dir.is_dir())
            .map(notify::PathOp::unwatch)
            .collect(),
    )
}

/// The watch ops of the dirs in CAME, with their subdirs: `mkdir -p a/b/c` sends 1 event, for `a`.
pub(super) fn watch_came(watch: &mut Watch, came: &[PathBuf], check: &mut Check<'_>) -> Vec<notify::PathOp> {
    let mut ops = Vec::new();

    for path in came {
        let Class::Work(work, rel) = watch.classify(path) else {
            continue;
        };

        // a known dir's path again: it was removed and made again (a branch switch), its new inode needs a watch
        let no_tree = !watch.trees.contains_key(&work);
        let real_dir = std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir());
        if no_tree || !real_dir {
            continue;
        }

        // the cache has every nested repo as ignored: only git knows if it is
        let skip = if nested(&work, &rel) {
            !check(&work, std::slice::from_ref(&rel)).is_empty()
        } else {
            ignored(watch, &work, &rel, check)
        };
        if skip {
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

/// The ops after a `.gitignore` in PATHS changed: newly ignored dirs unwatched, no longer ignored ones watched.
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

/// The nested repos in PATHS whose `.git` went away: normal dirs now.
pub(super) fn freed(paths: &[PathBuf]) -> impl Iterator<Item = PathBuf> {
    paths
        .iter()
        .filter(|path| path.file_name().is_some_and(|name| name == ".git") && !path.exists())
        .filter_map(|path| path.parent().map(Path::to_path_buf))
}

/// The ops after lost events: every tree walked again, every dir watched again (it can be a new one with an old name).
pub(super) fn rescan_ops(watch: &mut Watch, check: &mut Check<'_>) -> Vec<notify::PathOp> {
    let works: Vec<PathBuf> = watch.trees.keys().cloned().collect();
    let mut ops = Vec::new();

    for work in works {
        ops.extend(retree(watch, &work, check));

        let dirs = watch.trees.get(&work).into_iter().flatten();

        ops.extend(dirs.map(|dir| notify::PathOp::watch_non_recursive(dir.clone())));
    }

    ops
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

/// An op that fails (a dir gone before its watch) is traced and skipped, the rest still apply.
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
