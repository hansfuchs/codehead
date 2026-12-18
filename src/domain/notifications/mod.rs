use crate::domain::palette as theme;
use crate::engine::store::{self, Event, Kind as Ev};
use ratatui::style::Color;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};
/// Kinds, most urgent first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Kind {
    /// A question / permission request waits on the owner.
    Ask,
    Blocked,
    /// The flow waits on the owner (a gate, a loop at its max, a role with 0 agent).
    Gate,
    Error,
    /// A usage limit stopped an agent.
    Limit,
    Conflict,
    /// A check of the thread's PR failed.
    Ci,
    /// A comment / review on the thread's PR, not the owner's.
    Review,
    /// An agent wrote `@owner`.
    Mention,
    /// An agent finished a step (`set_status` review): the next step waits on the owner.
    Step,
    /// An agent replied on a review comment (changes view), unseen.
    Reply,
    /// An agent's context window ≥ 90 %.
    Context,
    /// The machine, not a thread: a tool codehead works with is missing.
    System,
    /// Every agent on the thread reported done.
    Done,
    /// Every PR of the thread is merged or closed (1 merged at least): archive it.
    Merged,
}

impl Kind {
    pub(crate) fn icon(self) -> &'static str {
        match self {
            Kind::Ask => "?",
            Kind::Blocked => "⏸",
            Kind::Gate => "◆",
            Kind::Error | Kind::Ci => "✗",
            Kind::Limit => "⧗",
            Kind::Conflict => "⇄",
            Kind::Review => "✎",
            Kind::Mention => "@",
            Kind::Step => "▷",
            Kind::Reply => "↳",
            Kind::Context => "◔",
            Kind::System => "⚙",
            Kind::Done => "✓",
            Kind::Merged => "⇲",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Kind::Ask => "question",
            Kind::Blocked => "blocked",
            Kind::Gate => "gate",
            Kind::Error => "error",
            Kind::Limit => "usage limit",
            Kind::Conflict => "conflict",
            Kind::Ci => "ci failed",
            Kind::Review => "review",
            Kind::Mention => "mention",
            Kind::Step => "step to review",
            Kind::Reply => "reply",
            Kind::Context => "context",
            Kind::System => "system",
            Kind::Done => "done",
            Kind::Merged => "shipped",
        }
    }

    pub(crate) fn color(self) -> Color {
        let palette = theme::pal();

        match self {
            Kind::Error | Kind::Conflict | Kind::Ci => palette.error(),
            Kind::Ask | Kind::Blocked | Kind::Gate => palette.attention(),
            Kind::Limit | Kind::Context | Kind::System => palette.caution(),
            Kind::Review | Kind::Mention | Kind::Step | Kind::Reply => palette.info(),
            Kind::Done | Kind::Merged => palette.success(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Note {
    pub thread: String,
    pub title: String,
    pub dir: PathBuf,
    pub kind: Kind,
    /// The agents it is about; empty: the thread (PR notes).
    pub agents: Vec<String>,
    /// Unix ms of the event: the jump target, the seen check.
    pub ts: u64,
    pub text: String,
    /// A reply note: the comment (the jump opens the changes view on it). A system note: the
    /// command that fixes it (enter copies it).
    pub comment: String,
}

impl Note {
    pub(crate) fn card(&self) -> crate::domain::thread_card::Card {
        crate::domain::thread_card::Card {
            id: self.thread.clone(),
            title: self.title.clone(),
            dir: Some(self.dir.clone()),
            ..Default::default()
        }
    }
}

// ---------- derive ----------

// ---------- state ----------

struct Cache {
    /// per thread: (log len, log mtime) → its derived notes, its last event ts
    logs: HashMap<String, LogSnapshot>,
    /// PR notes per thread (the last PR pass)
    prs: HashMap<String, Vec<Note>>,
    /// PR condition key → when codehead saw it first (stable ts across passes and restarts)
    first: HashMap<String, u64>,
    /// per thread: its comments file's time → its reply notes (unseen agent replies)
    replies: HashMap<String, (Option<SystemTime>, Vec<Note>)>,
    /// the machine's notes (the last PR pass): missing tools
    system: Vec<Note>,
}

static NOTES: Mutex<Vec<Note>> = Mutex::new(Vec::new());

/// Every agent on thread ID reported done, 0 turn since (the last pass's notes, seen or not).
pub(crate) fn reported_done(id: &str) -> bool {
    has_note(id, Kind::Done)
}

/// An agent on thread ID finished a step (`set_status` review), 0 turn since.
pub(crate) fn reported_review(id: &str) -> bool {
    has_note(id, Kind::Step)
}

/// Thread ID stands still until the owner acts: an agent reported blocked, a flow gate.
pub(crate) fn reported_waiting(id: &str) -> bool {
    has_note(id, Kind::Blocked) || has_note(id, Kind::Gate)
}

/// What thread ID waits for, in the words of its most urgent note (`NAME: question`).
pub(crate) fn waits_for(id: &str) -> Option<String> {
    let waits = |kind: Kind| matches!(kind, Kind::Ask | Kind::Blocked | Kind::Gate | Kind::Step);

    NOTES
        .lock()
        .ok()?
        .iter()
        .filter(|note| note.thread == id && waits(note.kind))
        .min_by_key(|note| note.kind)
        .map(|note| note.text.clone())
}

fn has_note(id: &str, kind: Kind) -> bool {
    NOTES
        .lock()
        .is_ok_and(|notes| notes.iter().any(|note| note.thread == id && note.kind == kind))
}

/// Every PR of a thread done, 1 merged at least: STATES of its PRs (several repos too).
pub(crate) fn all_merged(states: &[crate::infra::gh::State]) -> bool {
    use crate::infra::gh::State;
    states.contains(&State::Merged)
        && states
            .iter()
            .all(|state| matches!(state, State::Merged | State::Closed))
}

static LAST: OnceLock<Mutex<HashMap<String, u64>>> = OnceLock::new();
static SEEN: OnceLock<Mutex<HashMap<String, u64>>> = OnceLock::new();
/// Up with each change of the notes or the seen marks: the views redraw.
static VERSION: AtomicU64 = AtomicU64::new(0);

fn dir() -> PathBuf {
    crate::engine::data_dir().join("notify")
}

/// The seen and dismissed marks live in files (tests: in memory only, 0 file of the machine).
const STORED: bool = !cfg!(test);

fn load_map(name: &str) -> HashMap<String, u64> {
    if !STORED {
        return HashMap::new();
    }

    std::fs::read(dir().join(name))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save_map(name: &str, map: &HashMap<String, u64>) {
    if !STORED {
        return;
    }

    let _ = std::fs::create_dir_all(dir());

    if let Ok(bytes) = serde_json::to_vec(map) {
        let _ = crate::engine::write_atomic(&dir().join(name), &bytes);
    }
}

/// MARKS into the file NAME, joined with the marks there that KEEP lets through.
fn save_marks(name: &str, marks: &mut HashMap<String, u64>, keep: impl Fn(&str, u64) -> bool) {
    if STORED {
        join_file(&dir().join(name), marks, keep);
    }
}

/// Each codehead process holds its own copy of the marks: a write of 1 copy alone drops what the
/// others marked, and their notes come back. So the later time of each key wins, in the file at
/// PATH and in MARKS.
fn join_file(path: &std::path::Path, marks: &mut HashMap<String, u64>, keep: impl Fn(&str, u64) -> bool) {
    let _ = crate::engine::locked(&path.with_extension("lock"), || {
        let stored: HashMap<String, u64> = std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();

        for (key, at) in stored {
            let mark = marks.entry(key).or_insert(at);

            *mark = at.max(*mark);
        }

        marks.retain(|key, at| keep(key, *at));

        if let Ok(bytes) = serde_json::to_vec(marks) {
            let _ = crate::engine::write_atomic(path, &bytes);
        }
    });
}

fn seen() -> &'static Mutex<HashMap<String, u64>> {
    SEEN.get_or_init(|| Mutex::new(load_map("seen.json")))
}

pub(crate) fn version() -> u64 {
    VERSION.load(Ordering::Relaxed)
}

/// The owner saw thread THREAD up to TS (unix ms): its notes up to TS go.
pub(crate) fn mark_seen(thread: &str, ts: u64) {
    let Ok(mut marks) = seen().lock() else { return };
    if marks.get(thread).is_some_and(|&at| at >= ts) {
        return;
    }

    marks.insert(thread.to_string(), ts);
    save_marks("seen.json", &mut marks, |_, _| true);
    VERSION.fetch_add(1, Ordering::Relaxed);
}

/// Notes the owner dismissed 1 by 1 (`x` in the panel): their keys, with their ts (old ones
/// pruned). A dismissal hides that note only, never the thread's other notes (a pending ask).
static DISMISSED: OnceLock<Mutex<HashMap<String, u64>>> = OnceLock::new();

/// Dismissals older than this go: their notes are long gone.
const DISMISSED_KEEP_MS: u64 = 30 * 24 * 3600 * 1000;

fn dismissed() -> &'static Mutex<HashMap<String, u64>> {
    DISMISSED.get_or_init(|| Mutex::new(load_map("dismissed.json")))
}

/// How the key of every system note starts: 0 thread.
const SYSTEM_KEYS: &str = "|System|";

/// The key of 1 note: its thread, kind, time, comment.
fn note_key(note: &Note) -> String {
    format!("{}|{:?}|{}|{}", note.thread, note.kind, note.ts, note.comment)
}

/// The owner dismissed NOTE: only it goes.
pub(crate) fn dismiss(note: &Note) {
    let Ok(mut keys) = dismissed().lock() else { return };
    let now = crate::engine::now_ms();

    keys.insert(note_key(note), note.ts.max(now));

    // a system note holds while its tool is missing: its dismissal never ages out
    save_marks("dismissed.json", &mut keys, |key, at| {
        key.starts_with(SYSTEM_KEYS) || now.saturating_sub(at) < DISMISSED_KEEP_MS
    });

    VERSION.fetch_add(1, Ordering::Relaxed);
}

fn is_dismissed(keys: &HashMap<String, u64>, note: &Note) -> bool {
    keys.contains_key(&note_key(note))
}

/// The owner saw all of thread THREAD (its stream at the bottom).
pub(crate) fn mark_all_seen(thread: &str) {
    let last = LAST
        .get()
        .and_then(|latest| latest.lock().ok().and_then(|map| map.get(thread).copied()));

    if let Some(ts) = last {
        mark_seen(thread, ts);
    }
}

/// Unseen notes, most urgent first, then the newest; EXCEPT: the thread in view (0 notes of it).
/// Computed once per `version` and EXCEPT (a frame asks 2-3 times).
pub(crate) fn unseen(except: Option<&str>) -> Vec<Note> {
    type Memo = Option<(u64, Option<String>, Vec<Note>)>;
    static MEMO: Mutex<Memo> = Mutex::new(None);

    let version = version();

    // tests set the notes without a version step
    if cfg!(test) {
        return unseen_now(except);
    }

    if let Ok(memo) = MEMO.lock()
        && let Some((at, of, notes)) = memo.as_ref()
        && *at == version
        && of.as_deref() == except
    {
        return notes.clone();
    }

    let notes = unseen_now(except);

    if let Ok(mut memo) = MEMO.lock() {
        *memo = Some((version, except.map(String::from), notes.clone()));
    }

    notes
}

fn unseen_now(except: Option<&str>) -> Vec<Note> {
    let marks = seen().lock().map_or_default(|marks| marks.clone());
    let keys = dismissed().lock().map_or_default(|keys| keys.clone());
    let mut notes: Vec<Note> = NOTES.lock().map_or_default(|notes| notes.clone());

    // a reply note: unseen until the owner sees the reply in the changes view (0 seen mark) or
    // dismisses it. a system note has 0 thread to see: it stays until its tool is found, or
    // dismissed
    notes.retain(|note| {
        let marked = matches!(note.kind, Kind::Reply | Kind::System);

        (note.kind == Kind::System || Some(note.thread.as_str()) != except)
            && !is_dismissed(&keys, note)
            && (marked || marks.get(&note.thread).is_none_or(|&at| note.ts > at))
    });

    notes.sort_by(|left, right| left.kind.cmp(&right.kind).then(right.ts.cmp(&left.ts)));

    notes
}

/// Unseen notes of thread THREAD (the thread view: the marker while scrolled back).
pub(crate) fn unseen_of(thread: &str) -> Vec<Note> {
    let seen_at = seen()
        .lock()
        .ok()
        .and_then(|marks| marks.get(thread).copied())
        .unwrap_or(0);

    let keys = dismissed().lock().map_or_default(|keys| keys.clone());

    NOTES.lock().map_or_default(|notes| {
        notes
            .iter()
            .filter(|note| {
                note.thread == thread && note.kind != Kind::Reply && note.ts > seen_at && !is_dismissed(&keys, note)
            })
            .cloned()
            .collect()
    })
}

/// Time between 2 PR passes (GitHub sends 0 push to codehead).
const PR_EVERY: Duration = Duration::from_secs(180);

// ---------- header ----------

#[cfg(test)]
#[path = "notifications_tests.rs"]
mod tests;

mod notification_events;
pub(crate) use notification_events::*;

mod notification_worker;
pub(crate) use notification_worker::*;

mod system;

struct LogSnapshot {
    stamp: (u64, SystemTime),
    notes: Vec<Note>,
    latest: u64,
}
