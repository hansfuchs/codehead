use super::LogSnapshot;
use crate::infra::bus::{Part, Topic};
use crate::infra::gh;
use std::ops::ControlFlow;
use std::sync::atomic::AtomicU64;

use super::{
    Cache, Duration, HashMap, HashSet, Instant, Kind, LAST, Mutex, NOTES, Note, OnceLock, Ordering, PR_EVERY,
    SystemTime, VERSION, all_merged, derive, first_line, load_map, reply_notes, save_map, store,
};

/// Start the background poll (once per process).
pub(crate) fn start() {
    static ON: OnceLock<()> = OnceLock::new();

    if cfg!(test) || ON.set(()).is_err() {
        return;
    }

    // bus topics name the threads to read again; GitHub has 0 push, so the PR pass runs on its own timer
    let topics = crate::infra::bus::subscribe();

    std::thread::Builder::new()
        .name("notify".into())
        .spawn(move || {
            let open = |thread: &store::Thread| thread.state != "archived" && thread.state != "deleted";
            let cache = Cache {
                logs: HashMap::new(),
                prs: HashMap::new(),
                first: load_map("prs.json"),
                replies: HashMap::new(),
                system: Vec::new(),
            };
            let threads: HashMap<String, store::Thread> = store::all()
                .into_iter()
                .filter(open)
                .map(|thread| (thread.id.clone(), thread))
                .collect();
            let due: HashSet<String> = threads.keys().cloned().collect();
            let pr_at: Option<Instant> = None;

            poll_loop(&topics, &open, cache, threads, due, pr_at);
        })
        .ok();
}

fn poll_loop(
    topics: &crate::infra::bus::Topics,
    open: &impl Fn(&store::Thread) -> bool,
    mut cache: Cache,
    mut threads: HashMap<String, store::Thread>,
    mut due: HashSet<String>,
    mut pr_at: Option<Instant>,
) {
    loop {
        poll_due_pull_requests(&mut cache, &threads, &mut pr_at);

        read_due_threads(&mut cache, &threads, &mut due);

        publish(&threads, &cache);

        // the next topic, or the next PR pass
        let wait = pr_at.map_or(Duration::ZERO, |at| {
            crate::infra::gh::stretch(PR_EVERY).saturating_sub(at.elapsed())
        });

        let first = topics.recv_timeout(wait);

        for topic in first.into_iter().chain(std::iter::from_fn(|| topics.try_recv())) {
            dispatch_topic(topic, open, &mut threads, &mut due);
        }
    }
}

fn read_due_threads(cache: &mut Cache, threads: &HashMap<String, store::Thread>, due: &mut HashSet<String>) {
    for id in due.drain() {
        let Some(thread) = threads.get(&id) else {
            cache.logs.remove(&id);
            cache.replies.remove(&id);
            continue;
        };

        read_thread(thread, cache);
    }
}

fn reload_open_threads(
    open: impl Fn(&store::Thread) -> bool,
    threads: &mut HashMap<String, store::Thread>,
    due: &mut HashSet<String>,
) {
    *threads = store::all()
        .into_iter()
        .filter(open)
        .map(|thread| (thread.id.clone(), thread))
        .collect();
    due.extend(threads.keys().cloned());
}

fn poll_due_pull_requests(cache: &mut Cache, threads: &HashMap<String, store::Thread>, pr_at: &mut Option<Instant>) {
    if pr_at.is_none_or(|at| at.elapsed() > crate::infra::gh::stretch(PR_EVERY)) {
        *pr_at = Some(Instant::now());
        let list: Vec<store::Thread> = threads.values().cloned().collect();

        pr_pass(&list, cache);
        cache.system = super::system::notes();
    }
}

fn reload_thread(
    open: impl Fn(&store::Thread) -> bool,
    threads: &mut HashMap<String, store::Thread>,
    due: &mut HashSet<String>,
    id: String,
) {
    match store::load(&id).filter(|thread| open(thread) && thread.of.is_none()) {
        Some(thread) => threads.insert(id.clone(), thread),
        None => threads.remove(&id),
    };

    due.insert(id);
}
/// Read thread T's log (when it changed) and its comment replies (when the file changed).
pub(super) fn read_thread(thread: &store::Thread, cache: &mut Cache) {
    let path = store::events_path(&thread.id);

    if let Ok(meta) = std::fs::metadata(&path) {
        let key = (meta.len(), meta.modified().unwrap_or(SystemTime::UNIX_EPOCH));

        if cache.logs.get(&thread.id).is_none_or(|log| log.stamp != key) {
            let logged = store::events_tail(&thread.id, 512 << 10);
            let end = logged.last().map_or(0, |event| event.ts);
            let dir = thread.work_dir();
            let notes = derive(&logged, &thread.agents)
                .into_iter()
                .map(|(kind, agents, ts, text)| Note {
                    thread: thread.id.clone(),
                    title: thread.title.clone(),
                    dir: dir.clone(),
                    kind,
                    agents,
                    ts,
                    text,
                    comment: String::new(),
                })
                .collect();

            cache.logs.insert(
                thread.id.clone(),
                LogSnapshot {
                    stamp: key,
                    notes,
                    latest: end,
                },
            );
        }
    }

    // unseen agent replies on comments: read when the comments file changed
    let at = crate::domain::changes::comments_stamp(&thread.id);

    if cache.replies.get(&thread.id).is_none_or(|cached| cached.0 != at) {
        cache.replies.insert(thread.id.clone(), (at, reply_notes(thread)));
    }
}
/// The cached notes of THREAD under its title and dir of now: a rename changes 0 log.
pub(super) fn notes_of(thread: &store::Thread, cache: &Cache) -> Vec<Note> {
    let id = &thread.id;
    let replies = cache.replies.get(id).into_iter().flat_map(|cached| &cached.1);
    let logged = cache.logs.get(id).into_iter().flat_map(|log| &log.notes);
    let dir = thread.work_dir();

    replies
        .chain(logged)
        .chain(cache.prs.get(id).into_iter().flatten())
        .cloned()
        .map(|note| Note {
            title: thread.title.clone(),
            dir: dir.clone(),
            ..note
        })
        .collect()
}

/// The notes of every thread from the caches (0 read); a change wakes the UI.
pub(super) fn publish(threads: &HashMap<String, store::Thread>, cache: &Cache) {
    let mut all = cache.system.clone();
    let mut last = HashMap::new();
    let mut ids: Vec<&String> = threads.keys().collect();

    // a fixed order: the same notes compare equal
    ids.sort_by_key(|id| std::cmp::Reverse(threads[*id].updated));

    for id in ids {
        all.extend(notes_of(&threads[id], cache));

        if let Some(log) = cache.logs.get(id) {
            last.insert(id.clone(), log.latest);
        }
    }

    if let Ok(mut latest) = LAST.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        *latest = last;
    }

    if let Ok(mut notes) = NOTES.lock()
        && *notes != all
    {
        *notes = all;
        VERSION.fetch_add(1, Ordering::Relaxed);
        crate::infra::bus::wake();
    }
}
/// The remembered PRs of each thread: conflicts, failed checks, the latest comment of someone else.
#[derive(Default)]
struct PullRequestNotes {
    notes: Vec<Note>,
    states: Vec<gh::State>,
    seen: Vec<crate::domain::landed::PrSeen>,
}

/// A closed PR (a reopen is rare) is read every this many passes; a merged one never again.
const CLOSED_EVERY: u64 = 10;

static PASSES: AtomicU64 = AtomicU64::new(0);

/// The PRs of a pass: each read, or why not.
type Reads = HashMap<gh::PrRef, Result<gh::Pr, String>>;

/// PR is worth a read on pass PASS: a merged one never (final), a closed one every `CLOSED_EVERY` pass.
fn due(seen: &[crate::domain::landed::PrSeen], pr: &gh::PrRef, pass: u64) -> bool {
    let label = pr.label();

    match seen.iter().find(|one| one.label == label).map(|one| one.state) {
        Some(gh::State::Merged) => false,
        Some(gh::State::Closed) => pass.is_multiple_of(CLOSED_EVERY),
        _ => true,
    }
}

/// The remembered PRs of THREADS (PRS: per thread) a pass reads, each once.
fn due_prs(threads: &[store::Thread], prs: &[Vec<gh::PrRef>], pass: u64) -> Vec<gh::PrRef> {
    let mut out: Vec<gh::PrRef> = Vec::new();

    for (thread, remembered) in threads.iter().zip(prs) {
        let seen = crate::domain::landed::prs_of(&thread.id);

        out.extend(
            remembered
                .iter()
                .filter(|pr| due(&seen, pr, pass) && !out.contains(pr))
                .cloned()
                .collect::<Vec<_>>(),
        );
    }

    out
}

pub(super) fn pr_pass(threads: &[store::Thread], cache: &mut Cache) {
    let now = crate::engine::now_ms();
    let mut live: HashSet<String> = HashSet::new();
    let before_pass = std::mem::take(&mut cache.prs);
    let remembered: Vec<Vec<gh::PrRef>> = threads
        .iter()
        .map(|thread| crate::domain::pull_requests::remembered(&thread.id))
        .collect();
    let pass = PASSES.fetch_add(1, Ordering::Relaxed);
    let reads = gh::watch(&due_prs(threads, &remembered, pass));

    for (thread, prs) in threads.iter().zip(&remembered) {
        let mut snapshot = PullRequestNotes::default();
        let old = before_pass.get(&thread.id).map_or(&[][..], Vec::as_slice);

        read_pull_request_notes(cache, now, &mut live, thread, &mut snapshot, (prs, old, &reads));

        crate::domain::landed::set_prs(&thread.id, &snapshot.seen);

        // work after the merge (new commits, files): 0 archive offer
        if all_merged(&snapshot.states) && !crate::domain::landed::of(&thread.id).is_some_and(|land| land.open()) {
            let key = format!("merged:{}", thread.id);
            let ts = *cache.first.entry(key.clone()).or_insert(now);

            live.insert(key);

            let text = merged_text(prs);

            snapshot.notes.push(Note {
                thread: thread.id.clone(),
                title: thread.title.clone(),
                dir: thread.work_dir(),
                kind: Kind::Merged,
                agents: Vec::new(),
                ts,
                text,
                comment: String::new(),
            });
        }

        if !snapshot.notes.is_empty() {
            cache.prs.insert(thread.id.clone(), snapshot.notes);
        }
    }

    let before = cache.first.len();

    cache.first.retain(|key, _| live.contains(key));

    if cache.first.len() != before || !live.is_empty() {
        save_map("prs.json", &cache.first);
    }
}

fn read_pull_request_notes(
    cache: &mut Cache,
    now: u64,
    live: &mut HashSet<String>,
    thread: &store::Thread,
    snapshot: &mut PullRequestNotes,
    (prs, old, reads): (&[gh::PrRef], &[Note], &Reads),
) {
    for pr_ref in prs {
        // not read (skipped as merged or closed, or failed): the last pass's view stays
        let Some(Ok(pr)) = reads.get(pr_ref) else {
            keep_unread(cache, live, snapshot, (thread, pr_ref, old));
            continue;
        };

        snapshot.states.push(pr.state);
        snapshot.seen.push(crate::domain::landed::PrSeen {
            label: pr_ref.label(),
            state: pr.state,
            head: pr.head.clone(),
            head_oid: pr.head_oid.clone(),
        });

        if let ControlFlow::Break(()) = skip_closed_pull_request(pr) {
            continue;
        }

        let add = |kind: Kind, key: String, ts: Option<u64>, text: String| {
            let ts = ts.unwrap_or_else(|| *cache.first.entry(key.clone()).or_insert(now));

            live.insert(key);
            snapshot.notes.push(Note {
                thread: thread.id.clone(),
                title: thread.title.clone(),
                dir: thread.work_dir(),
                kind,
                agents: Vec::new(),
                ts,
                text,
                comment: String::new(),
            });
        };

        report_pull_request(pr_ref, pr, add);
    }
}

/// A PR not read this pass (offline, rate limit) keeps its last state: 0 note comes back as new.
fn keep_unread(
    cache: &Cache,
    live: &mut HashSet<String>,
    snapshot: &mut PullRequestNotes,
    (thread, pr_ref, old): (&store::Thread, &crate::infra::gh::PrRef, &[Note]),
) {
    let key = pr_ref.key();
    let label = pr_ref.label();
    let seen = crate::domain::landed::prs_of(&thread.id)
        .into_iter()
        .find(|pr| pr.label == label);

    // `label: `: every note of the PR itself; not `#61`'s, not the `merged` one (`pr_pass` adds it)
    let prefix = format!("{label}: ");

    live.extend(cache.first.keys().filter(|first| first.contains(&key)).cloned());
    snapshot
        .notes
        .extend(old.iter().filter(|note| note.text.starts_with(&prefix)).cloned());
    snapshot
        .states
        .push(seen.as_ref().map_or(gh::State::Open, |pr| pr.state));
    snapshot.seen.extend(seen);
}

fn report_pull_request(pr_ref: &gh::PrRef, pr: &gh::Pr, mut add: impl FnMut(Kind, String, Option<u64>, String)) {
    if pr.conflicts() {
        add(
            Kind::Conflict,
            format!("conflict:{}", pr_ref.key()),
            None,
            format!("{}: merge conflict with {}", pr_ref.label(), pr.base),
        );
    }

    let failed: Vec<&str> = pr
        .checks
        .iter()
        .filter(|check| check.verdict == gh::Verdict::Fail)
        .map(|check| check.name.as_str())
        .collect();

    if !failed.is_empty() {
        add(
            Kind::Ci,
            format!("ci:{}:{}", pr_ref.key(), pr.head_oid),
            None,
            format!("{}: {} failed", pr_ref.label(), failed.join(", ")),
        );
    }

    let latest = pr
        .threads
        .iter()
        .flat_map(|thread| std::iter::once(&thread.root).chain(&thread.replies))
        .filter(|comment| !comment.mine)
        .max_by_key(|comment| comment.created);

    if let Some(comment) = latest {
        add(
            Kind::Review,
            String::new(),
            Some(comment.created * 1000),
            format!("{}: {}: {}", pr_ref.label(), comment.author, first_line(&comment.body)),
        );
    }
}

fn merged_text(prs: &[crate::infra::gh::PrRef]) -> String {
    if prs.len() == 1 {
        format!("{} merged: archive the thread?", prs[0].label())
    } else {
        format!("all {} PRs merged / closed: archive the thread?", prs.len())
    }
}

fn skip_closed_pull_request(pr: &crate::infra::gh::Pr) -> ControlFlow<()> {
    if !matches!(pr.state, crate::infra::gh::State::Open | crate::infra::gh::State::Draft) {
        return ControlFlow::Break(());
    }

    ControlFlow::Continue(())
}

fn dispatch_topic(
    topic: Topic,
    open: &impl Fn(&store::Thread) -> bool,
    threads: &mut HashMap<String, store::Thread>,
    due: &mut HashSet<String>,
) {
    match topic {
        Topic::Thread(id, Part::Meta) => {
            reload_thread(open, threads, due, id);
        }
        Topic::Thread(id, Part::Log | Part::Comments) if threads.contains_key(&id) => {
            due.insert(id);
        }
        Topic::Rescan(root) if root == crate::infra::watch::canon(&store::threads_dir()) => {
            reload_open_threads(open, threads, due);
        }
        _ => {}
    }
}

#[cfg(test)]
#[path = "notifications_worker_tests.rs"]
mod tests;
