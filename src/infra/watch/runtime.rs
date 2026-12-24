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
pub(super) fn run(watcher: notify::RecommendedWatcher, threads: &Path, rx: &Receiver<Msg>) {
    let threads = canon(threads);
    let _ = std::fs::create_dir_all(&threads);
    let watch = Watch {
        threads: threads.clone(),
        gits: Vec::new(),
        works: Vec::new(),
        plain: HashSet::new(),
        ignores: HashMap::new(),
        trees: HashMap::new(),
    };
    let all = threads_by_id(&threads);

    let mut state = WatchLoop {
        watcher,
        rx,
        threads,
        watch,
        roots_watched: HashSet::new(),
        shown: HashMap::new(),
        all,
        roots_due: true,
        settle: Settle::default(),
    };

    while run_once(&mut state).is_continue() {}
}

fn threads_by_id(threads: &Path) -> HashMap<String, store::Thread> {
    store::all_in(threads)
        .into_iter()
        .map(|thread| (thread.id.clone(), thread))
        .collect()
}

fn run_once(state: &mut WatchLoop<'_>) -> ControlFlow<()> {
    if std::mem::take(&mut state.roots_due) {
        update_watch_roots(state);
    }

    let Ok(next) = next_message(state.rx, &state.settle) else {
        return ControlFlow::Break(());
    };

    if let Some(first) = next {
        let came = handle_events(first, state);

        tree::apply(&mut state.watcher, came);
    }

    for work in state.settle.due(Instant::now()) {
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
fn handle_events(first: Msg, state: &mut WatchLoop<'_>) -> Vec<notify::PathOp> {
    let mut paths = Vec::new();
    let mut came = Vec::new();
    let mut lost = false;

    for message in std::iter::once(first).chain(std::iter::from_fn(|| state.rx.try_recv().ok())) {
        match message {
            Msg::Paths(changed) => paths.extend(changed),
            Msg::Came(new) => came.extend(new),
            Msg::Rescan => {
                state.all = threads_by_id(&state.threads);
                state.roots_due = true;
                lost = true;

                publish_rescans(&state.roots_watched);
            }
            Msg::Show(token, directory) => {
                state.roots_due |= update_shown(&mut state.shown, token, directory);
            }
        }
    }

    let now = Instant::now();

    for topic in state.watch.topics(&paths, &mut check_ignore) {
        // a work tree edit: out when its burst settled (`run_once`)
        if let Topic::Work(work) = topic {
            state.settle.hold(work, now);

            continue;
        }

        // a thread's checkouts or a branch switch: other roots
        if let Topic::Thread(id, Part::Meta) = &topic {
            match store::load_in(&state.threads, id) {
                Some(thread) => state.all.insert(id.clone(), thread),
                None => state.all.remove(id),
            };

            state.roots_due = true;
        }

        state.roots_due |= matches!(topic, Topic::Git(_, Git::Worktree(_)));
        bus::publish(&topic);
    }

    came.extend(tree::freed(&paths));

    let mut ops = tree::retree_ops(&mut state.watch, &paths, &mut check_ignore);

    if lost {
        ops.extend(tree::rescan_ops(&mut state.watch, &mut check_ignore));
    }

    ops.extend(tree::watch_came(&mut state.watch, &came, &mut check_ignore));

    ops
}

struct WatchLoop<'context> {
    watcher: notify::RecommendedWatcher,
    rx: &'context Receiver<Msg>,
    threads: PathBuf,
    watch: Watch,
    roots_watched: HashSet<PathBuf>,
    shown: HashMap<u64, PathBuf>,
    all: HashMap<String, store::Thread>,
    roots_due: bool,
    settle: Settle,
}

fn update_watch_roots(state: &mut WatchLoop<'_>) {
    let watch = &mut state.watch;
    let list: Vec<store::Thread> = state.all.values().cloned().collect();
    let views: Vec<PathBuf> = state.shown.values().cloned().collect();
    let (gits, works) = roots(&list, &views);

    watch.set(gits, works);
    let want: HashSet<PathBuf> = std::iter::once(state.threads.clone())
        .chain(watch.gits.iter().cloned())
        .chain(watch.works.iter().cloned())
        .collect();
    let removed: Vec<PathBuf> = state.roots_watched.difference(&want).cloned().collect();
    let added: Vec<PathBuf> = want.difference(&state.roots_watched).cloned().collect();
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

    tree::apply(&mut state.watcher, ops);

    // new roots: what happened before their watch is unknown (at the 1st set the readers read all anyway)
    if !state.roots_watched.is_empty() {
        publish_rescans(&added);
    }

    state.roots_watched = want;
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
