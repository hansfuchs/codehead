use super::settle::Settle;
use super::tree;
use super::{
    ControlFlow, Git, HashMap, HashSet, Msg, Part, PathBuf, Receiver, Topic, Watch, bus, canon, check_ignore, roots,
    store,
};
use std::path::Path;
use std::sync::mpsc::RecvTimeoutError;
use std::time::Instant;
/// The watcher thread: roots, classify, publish.
pub(super) fn run(mut watcher: notify::RecommendedWatcher, threads: &Path, rx: &Receiver<Msg>) {
    let threads = canon(threads);
    let _ = std::fs::create_dir_all(&threads);
    let mut watch = Watch {
        threads: threads.clone(),
        gits: Vec::new(),
        works: Vec::new(),
        plain: HashSet::new(),
        ignores: HashMap::new(),
        trees: HashMap::new(),
    };
    let mut roots_watched: HashSet<PathBuf> = HashSet::new();
    let mut shown: HashMap<u64, PathBuf> = HashMap::new();
    let mut all: HashMap<String, store::Thread> = store::all_in(&threads)
        .into_iter()
        .map(|thread| (thread.id.clone(), thread))
        .collect();
    let mut roots_due = true;
    let mut settle = Settle::default();

    loop {
        if let ControlFlow::Break(()) = run_once(WatchLoop {
            watcher: &mut watcher,
            rx,
            threads: &threads,
            watch: &mut watch,
            roots_watched: &mut roots_watched,
            shown: &mut shown,
            all: &mut all,
            roots_due: &mut roots_due,
            settle: &mut settle,
        }) {
            return;
        }
    }
}

fn run_once(settings: WatchLoop<'_>) -> ControlFlow<()> {
    let WatchLoop {
        watcher,
        rx,
        threads,
        watch,
        roots_watched,
        shown,
        all,
        roots_due,
        settle,
    } = settings;

    if *roots_due {
        *roots_due = false;
        update_watch_roots(watcher, threads, watch, roots_watched, shown, all);
    }

    let Ok(next) = next_message(rx, settle) else {
        return ControlFlow::Break(());
    };

    if let Some(first) = next {
        let came = handle_events(
            first,
            Vec::new(),
            WatchEvents {
                rx,
                threads,
                watch,
                roots_watched,
                shown,
                all,
                roots_due,
                settle: &mut *settle,
            },
        );

        tree::apply(watcher, came);
    }

    for work in settle.due(Instant::now()) {
        bus::publish(&Topic::Work(work));
    }

    ControlFlow::Continue(())
}

/// The next message; None: a held work tree's deadline came first. Err: the senders are gone.
fn next_message(rx: &Receiver<Msg>, settle: &Settle) -> Result<Option<Msg>, ()> {
    let Some(deadline) = settle.next() else {
        return rx.recv().map(Some).map_err(|_| ());
    };

    match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        Ok(message) => Ok(Some(message)),
        Err(RecvTimeoutError::Timeout) => Ok(None),
        Err(RecvTimeoutError::Disconnected) => Err(()),
    }
}

/// Classify and publish the queued events. The watch ops of the dirs that came: out.
fn handle_events(first: Msg, mut paths: Vec<PathBuf>, settings: WatchEvents<'_>) -> Vec<notify::PathOp> {
    let WatchEvents {
        rx,
        threads,
        watch,
        roots_watched,
        shown,
        all,
        roots_due,
        settle,
    } = settings;
    let mut came = Vec::new();
    let mut lost = false;

    for message in std::iter::once(first).chain(std::iter::from_fn(|| rx.try_recv().ok())) {
        match message {
            Msg::Paths(changed) => paths.extend(changed),
            Msg::Came(new) => came.extend(new),
            Msg::Rescan => {
                *all = store::all_in(threads)
                    .into_iter()
                    .map(|thread| (thread.id.clone(), thread))
                    .collect();
                *roots_due = true;
                lost = true;

                publish_rescans(&*roots_watched);
            }
            Msg::Show(token, directory) => {
                *roots_due |= update_shown(shown, token, directory);
            }
        }
    }

    let now = Instant::now();

    for topic in watch.topics(&paths, &mut check_ignore) {
        // a work tree edit: out when its burst settled (`run_once`)
        if let Topic::Work(work) = topic {
            settle.hold(work, now);

            continue;
        }

        // a thread's checkouts or a branch switch: other roots
        if let Topic::Thread(id, Part::Meta) = &topic {
            match store::load_in(threads, id) {
                Some(thread) => all.insert(id.clone(), thread),
                None => all.remove(id),
            };

            *roots_due = true;
        }

        *roots_due |= matches!(topic, Topic::Git(_, Git::Worktree(_)));
        bus::publish(&(topic));
    }

    came.extend(tree::freed(&paths));

    let mut ops = tree::retree_ops(watch, &paths, &mut check_ignore);

    if lost {
        ops.extend(tree::rescan_ops(watch, &mut check_ignore));
    }

    ops.extend(tree::watch_came(watch, &came, &mut check_ignore));

    ops
}

struct WatchLoop<'context> {
    watcher: &'context mut notify::RecommendedWatcher,
    rx: &'context Receiver<Msg>,
    threads: &'context PathBuf,
    watch: &'context mut Watch,
    roots_watched: &'context mut HashSet<PathBuf>,
    shown: &'context mut HashMap<u64, PathBuf>,
    all: &'context mut HashMap<String, store::Thread>,
    roots_due: &'context mut bool,
    settle: &'context mut Settle,
}

struct WatchEvents<'context> {
    rx: &'context Receiver<Msg>,
    threads: &'context Path,
    watch: &'context mut Watch,
    roots_watched: &'context mut HashSet<PathBuf>,
    shown: &'context mut HashMap<u64, PathBuf>,
    all: &'context mut HashMap<String, store::Thread>,
    roots_due: &'context mut bool,
    settle: &'context mut Settle,
}

fn update_watch_roots(
    watcher: &mut notify::RecommendedWatcher,
    threads: &Path,
    watch: &mut Watch,
    roots_watched: &mut HashSet<PathBuf>,
    shown: &HashMap<u64, PathBuf>,
    all: &HashMap<String, store::Thread>,
) {
    let list: Vec<store::Thread> = all.values().cloned().collect();
    let views: Vec<PathBuf> = shown.values().cloned().collect();
    let (gits, works) = roots(&list, &views);

    watch.set(gits, works);
    let want: HashSet<PathBuf> = std::iter::once(threads.to_path_buf())
        .chain(watch.gits.iter().cloned())
        .chain(watch.works.iter().cloned())
        .collect();
    let removed: Vec<PathBuf> = roots_watched.difference(&want).cloned().collect();
    let added: Vec<PathBuf> = want.difference(&*roots_watched).cloned().collect();
    if removed.is_empty() && added.is_empty() {
        return;
    }

    let mut ops: Vec<notify::PathOp> = Vec::new();

    for path in &removed {
        ops.extend(tree::unwatch_tree(watch, path).unwrap_or_else(|| vec![notify::PathOp::unwatch(path.clone())]));
    }

    for path in &added {
        ops.extend(root_ops(watch, path));
    }

    tree::apply(watcher, ops);

    // new roots: what happened before their watch is unknown (at the 1st set the readers read all anyway)
    if !roots_watched.is_empty() {
        publish_rescans(&added);
    }

    *roots_watched = want;
}

/// The watch ops of root PATH: a work tree without its ignored dirs, a dir without git only its own entries.
pub(super) fn root_ops(watch: &mut Watch, path: &Path) -> Vec<notify::PathOp> {
    if watch.plain.contains(path) {
        return vec![notify::PathOp::watch_non_recursive(path.to_path_buf())];
    }

    if tree::PER_DIR && watch.works.iter().any(|work| work == path) {
        return tree::watch_tree(watch, path, &mut check_ignore);
    }

    vec![notify::PathOp::watch_recursive(path.to_path_buf())]
}

fn update_shown(shown: &mut HashMap<u64, PathBuf>, token: u64, dir: Option<PathBuf>) -> bool {
    match dir {
        Some(dir) => shown.insert(token, dir.clone()).as_ref().is_none_or(|old| *old != dir),
        None => shown.remove(&token).is_some(),
    }
}

fn publish_rescans<'path>(paths: impl IntoIterator<Item = &'path PathBuf>) {
    for path in paths {
        bus::publish(&Topic::Rescan(path.clone()));
    }
}
