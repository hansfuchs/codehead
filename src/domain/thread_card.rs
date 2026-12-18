//! Thread cards: the thread header of the thread view and the thread lists.
//! Sources: the thread records, the hosts (agents at work), the event logs (last agent event).
//! Unread: an agent event newer than the last time codehead showed the thread (`seen.json` in
//! `config::cache_dir`).

use std::collections::HashMap;
use std::path::PathBuf;

use crate::domain::thread_need::Need;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Card {
    pub id: String,
    pub title: String,
    pub state: String,
    #[serde(flatten)]
    pub agents: AgentActivity,
    #[serde(flatten)]
    pub completion: Completion,
    pub unread: bool,
    /// Last activity, unix ms: the last agent item, else the thread's update time.
    pub activity: u64,
    /// Worktree (else project dir) of the thread: the thread view works there.
    pub dir: Option<PathBuf>,
    pub branch: String,
    /// Main checkout of the thread's git repo (repo filter of the threads sidebar).
    pub repo: Option<PathBuf>,
    /// The prompt holds an unsent message (the thread view's draft on disk).
    pub draft: bool,
    /// Work not in the base yet (open) or 0 left (shipped: ready to archive). None: 0 read yet.
    #[serde(default)]
    pub land: Option<crate::domain::landed::Land>,
    /// DIR is a linked worktree codehead made (delete / archive remove it).
    #[serde(default)]
    pub worktree: bool,
    #[serde(flatten)]
    pub lineage: Lineage,
    /// Processes its agents left running after they ended (a dev server, a watcher): archive
    /// ends them. 0 while an agent runs (its own processes count there).
    #[serde(default)]
    pub leftover: usize,
    /// What its processes use (agents, dev servers): CPU, RAM, ports.
    #[serde(default)]
    pub usage: crate::infra::process_usage::Usage,
    /// The owner's status, while it counts (`store::Mark::holds`): it wins over LAND.
    #[serde(default)]
    pub mark: Option<crate::engine::store::Mark>,
    /// The thread's space (None: 0 space): the bar in column 0, the space filter row.
    #[serde(default)]
    pub space: Option<String>,
    /// What it waits for (`Card::need`): the question, the step's note, who answered.
    #[serde(default)]
    pub reason: Option<String>,
}

/// Where a card sits in its chain (`domain::lineage`).
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Lineage {
    /// The root id of the chain (empty: an older snapshot, the card's own id).
    #[serde(default)]
    pub chain: String,
    #[serde(default)]
    pub parent: Option<String>,
    /// `handoff` / `branch`; None: the root.
    #[serde(default)]
    pub relation: Option<String>,
}

impl Card {
    pub(crate) fn archived(&self) -> bool {
        self.state == "archived"
    }

    /// 0 work left to land: the branch landed / abandoned, or 0 code and every agent done (a new
    /// thread has 0 code too: not shipped; a step to review, a flow gate: not yet). Landed work stays shipped
    /// with a step to review: 0 step waits on work that is in the base. The owner's mark wins.
    pub(crate) fn shipped(&self) -> bool {
        use crate::domain::landed::Land;

        if let Some(mark) = self.mark {
            return mark.state == crate::engine::store::MarkState::Shipped;
        }

        match &self.land {
            Some(Land::Landed | Land::Abandoned(_)) => true,
            Some(Land::NoCode) => self.completion.done && !self.completion.review && !self.completion.waits,
            _ => false,
        }
    }

    /// 0 code, agents not done, idle 3 days at NOW (unix ms): the owner decides. A marked thread:
    /// the owner decided.
    pub(crate) fn stale(&self, now: u64) -> bool {
        self.mark.is_none()
            && crate::domain::landed::stale(self.land.as_ref(), self.completion.done, self.activity, now)
    }
}

impl Card {
    /// The root id of the card's chain.
    pub(crate) fn chain(&self) -> &str {
        if self.lineage.chain.is_empty() {
            &self.id
        } else {
            &self.lineage.chain
        }
    }

    /// 1st line of the title, "untitled" for none.
    pub(crate) fn name(&self) -> String {
        let title = self.title.lines().next().unwrap_or_default().trim();

        if title.is_empty() {
            "untitled".into()
        } else {
            title.to_string()
        }
    }
}

fn seen_path() -> PathBuf {
    crate::infra::config::cache_dir().join("seen.json")
}

/// The marks of threads that are gone (deleted, a test's) out of SEEN: each card read parses the
/// file. THREADS: the listed ones; a sub-thread (0 card) keeps its mark while its dir is there.
fn prune_seen(seen: &mut HashMap<String, u64>, threads: &[crate::domain::threads::Thread]) -> bool {
    let listed: std::collections::HashSet<&str> = threads.iter().map(|thread| thread.id.as_str()).collect();
    let before = seen.len();

    seen.retain(|id, _| listed.contains(id.as_str()) || crate::engine::store::thread_dir(id).is_dir());
    seen.len() != before
}

fn read_seen() -> HashMap<String, u64> {
    std::fs::read_to_string(seen_path())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn write_seen(seen: &HashMap<String, u64>) {
    let path = seen_path();

    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }

    if let Ok(json) = serde_json::to_string(seen) {
        let tmp = path.with_extension("tmp");

        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(tmp, path);
        }
    }
}

/// An agent event in thread ID since codehead last showed it.
pub(crate) fn unread(id: &str) -> bool {
    matches!((last_item(id), read_seen().get(id)), (Some(at), Some(seen)) if at > *seen)
}

/// Thread ID shown now: its agent items so far are read.
pub(crate) fn mark_seen(id: &str) {
    mark_seen_at(id, false);
}

/// The view ends: its thread is read up to now, 0 throttle.
pub(crate) fn mark_seen_now(id: &str) {
    mark_seen_at(id, true);
}

fn mark_seen_at(id: &str, force: bool) {
    if id.is_empty() {
        return;
    }

    let mut seen = read_seen();
    let now = crate::engine::now_ms();

    // the thread view marks every 3s: 1 write per 15s is enough (its last mark comes at its end)
    if !force && seen.get(id).is_some_and(|at| now.saturating_sub(*at) < 15_000) {
        return;
    }

    seen.insert(id.to_string(), now);
    write_seen(&seen);
}

/// Thread ID has an unsent message: its prompt draft (`prompt.json`, written by the thread view
/// after each key, gone once empty) has text, or a send the host has not taken yet.
pub(crate) fn has_draft(id: &str) -> bool {
    let Ok(raw) = std::fs::read_to_string(crate::engine::store::thread_dir(id).join("prompt.json")) else {
        return false;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return false;
    };

    let text = value["text"].as_str().is_some_and(|text| !text.trim().is_empty());
    let unsent = value["unsent"].as_array().is_some_and(|unsent| !unsent.is_empty());

    text || unsent
}

/// Time of the last agent event of thread ID (its text, error, question), unix ms. Reads
/// only the tail of the log (64 KB), once per log content (`store::memo_of_log`).
pub(crate) fn last_item(id: &str) -> Option<u64> {
    last_words(id).map(|(at, _)| at)
}

/// The time of an agent event, its agent.
type Words = (u64, Option<String>);

fn last_words(id: &str) -> Option<Words> {
    static KNOWN: std::sync::LazyLock<crate::engine::store::FileMemo<Option<Words>>> =
        std::sync::LazyLock::new(Default::default);

    crate::engine::store::memo_of_log(&KNOWN, id, read_last_words).flatten()
}

fn read_last_words(path: &std::path::Path, len: u64) -> Option<Words> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path).ok()?;

    file.seek(SeekFrom::Start(len.saturating_sub(64 << 10))).ok()?;
    let mut buf = String::new();

    file.read_to_string(&mut buf).ok()?;

    buf.lines()
        .rev()
        .filter_map(|line| serde_json::from_str::<crate::engine::store::Event>(line).ok())
        .find_map(|event| {
            use crate::engine::store::Kind;
            matches!(event.kind, Kind::Text { .. } | Kind::Error { .. } | Kind::Ask { .. })
                .then_some((event.ts, event.agent))
        })
}

/// Every thread (archived ones too: `Card::archived`), newest activity first.
pub(crate) fn load() -> Vec<Card> {
    // `ps` (4 ms) beside the file reads
    let processes = std::thread::spawn(crate::infra::process::per_thread);
    let threads: Vec<_> = crate::domain::threads::all_threads_lite()
        .into_iter()
        .filter(|thread| thread.state != "deleted")
        .collect();

    let mut seen = read_seen();
    let mut new_seen = prune_seen(&mut seen, &threads);

    // the file reads of each thread on several OS threads: 140 threads read 1 by 1 cost 14 ms cold
    let reads = crate::infra::background::par_map(&threads, Reads::of);
    let processes = processes.join().unwrap_or_default();

    let mut cards: Vec<Card> = threads
        .into_iter()
        .zip(reads)
        .map(|(thread, reads)| {
            let unread = match (reads.last(), seen.get(&thread.id)) {
                (Some(at), Some(seen_at)) => at > *seen_at,
                // a thread codehead never showed: its items so far count as read
                (Some(at), None) => {
                    seen.insert(thread.id.clone(), at);
                    new_seen = true;
                    false
                }
                (None, _) => false,
            };

            card_of(thread, reads, unread, &processes)
        })
        .collect();

    if new_seen {
        write_seen(&seen);
    }

    cards.sort_by_key(|card| std::cmp::Reverse(card.activity));

    cards
}

/// What a card reads from the files of 1 thread.
struct Reads {
    words: Option<Words>,
    draft: bool,
    land: Option<crate::domain::landed::Land>,
    completion: Completion,
    repo: Option<PathBuf>,
    dir: Option<PathBuf>,
    worktree: bool,
}

impl Reads {
    fn last(&self) -> Option<u64> {
        self.words.as_ref().map(|(at, _)| *at)
    }

    fn of(thread: &crate::domain::threads::Thread) -> Reads {
        Reads {
            words: last_words(&thread.id),
            draft: has_draft(&thread.id),
            land: crate::domain::landed::of(&thread.id),
            completion: completion_of(&thread.id),
            repo: crate::domain::threads::repo_of_thread(thread),
            dir: dir_of(thread),
            worktree: thread
                .worktree
                .as_deref()
                .is_some_and(|worktree| std::path::Path::new(worktree).is_dir()),
        }
    }
}

fn card_of(
    thread: crate::domain::threads::Thread,
    reads: Reads,
    unread: bool,
    processes: &HashMap<String, crate::infra::process_usage::Usage>,
) -> Card {
    let last = reads.last();

    let mut card = Card {
        leftover: leftover_of(&thread, processes),
        usage: processes.get(&thread.id).cloned().unwrap_or_default(),
        mark: thread.mark.filter(|mark| mark.holds(last)),
        space: thread.space,
        repo: reads.repo,
        agents: crate::domain::thread_card::AgentActivity {
            busy: thread.busy,
            monitoring: thread.watching,
            blocked: thread.needs.as_deref() == Some("question"),
            live: thread.live,
        },

        unread,
        activity: last.unwrap_or(0).max(thread.updated * 1000),
        dir: reads.dir,
        branch: thread.branch.clone().unwrap_or_default(),
        draft: reads.draft,
        land: reads.land,
        completion: reads.completion,
        worktree: reads.worktree,
        lineage: Lineage {
            chain: thread.chain,
            parent: thread.parent,
            relation: thread.relation,
        },
        id: thread.id,
        title: thread.title,
        state: thread.state,
        reason: None,
    };

    card.reason = crate::domain::thread_need::reason(&card, reads.words.and_then(|(_, agent)| agent));

    card
}

/// What the agents of thread ID reported last (the notes of the last pass).
fn completion_of(id: &str) -> Completion {
    Completion {
        done: crate::domain::notifications::reported_done(id),
        review: crate::domain::notifications::reported_review(id),
        waits: crate::domain::notifications::reported_waiting(id),
    }
}

/// THREAD's processes in PROCESSES (`process::per_thread`) while 0 agent of it runs.
fn leftover_of(
    thread: &crate::domain::threads::Thread,
    processes: &HashMap<String, crate::infra::process_usage::Usage>,
) -> usize {
    if thread.live > 0 || thread.state == "archived" {
        return 0;
    }

    processes.get(&thread.id).map_or(0, |usage| usage.processes)
}

/// The thread's worktree, else its dir (the 1st that exists).
fn dir_of(thread: &crate::domain::threads::Thread) -> Option<PathBuf> {
    [thread.worktree.clone(), thread.dir.clone()]
        .into_iter()
        .flatten()
        .map(PathBuf::from)
        .find(|dir| dir.is_dir())
}

/// Fuzzy filter (title, branch) of CARDS: best match first; empty Q: all, order kept.
pub(crate) fn filter(cards: &[Card], query: &str) -> Vec<usize> {
    // `kind:fix`, `area:menu`, `project:slug`: exact filters; the other words: the fuzzy match
    let mut words = Vec::new();
    let mut keep = Vec::new();

    for word in query.split_whitespace() {
        if let Some(filter) = CardFilter::parse(word) {
            keep.push(filter.resolved(cards));
        } else {
            words.push(word);
        }
    }

    let fuzzy_query = words.join(" ");
    let passes = |card: &Card| keep.iter().all(|filter| filter.matches(card));

    if fuzzy_query.is_empty() {
        return (0..cards.len()).filter(|&i| passes(&cards[i])).collect();
    }

    let mut hits: Vec<(i64, usize)> = cards
        .iter()
        .enumerate()
        .filter(|(_, card)| passes(card))
        .filter_map(|(i, card)| {
            crate::domain::matcher::fuzzy(&fuzzy_query, &format!("{} {}", card.name(), card.branch))
                .map(|score| (score, i))
        })
        .collect();

    hits.sort_by_key(|(score, i)| (std::cmp::Reverse(*score), *i));

    hits.into_iter().map(|(_, i)| i).collect()
}

enum CardFilter {
    Kind(String),
    Area(String),
    Chain(String),
    /// `repo:NAME`: the repo's dir name starts with NAME.
    Repo(String),
    /// `is:STATE`: working, blocked (a question waits), review (a step to review), done, unread,
    /// draft, archived, shipped.
    Is(String),
}

impl CardFilter {
    fn parse(word: &str) -> Option<Self> {
        let (key, value) = word.split_once(':')?;
        if value.is_empty() {
            return None;
        }

        match key {
            "kind" => Some(Self::Kind(value.to_lowercase())),
            "area" => Some(Self::Area(value.to_lowercase())),
            "chain" => Some(Self::Chain(value.to_lowercase())),
            "repo" => Some(Self::Repo(value.to_lowercase())),
            "is" => Some(Self::Is(value.to_lowercase())),
            _ => None,
        }
    }

    /// `chain:ID`: ID (a prefix too) of any thread of the chain → the chain's root.
    fn resolved(self, cards: &[Card]) -> Self {
        let Self::Chain(id) = &self else {
            return self;
        };

        cards
            .iter()
            .find(|card| card.id.starts_with(id.as_str()) || card.chain().starts_with(id.as_str()))
            .map_or(self, |card| Self::Chain(card.chain().to_string()))
    }

    fn matches(&self, card: &Card) -> bool {
        match self {
            Self::Kind(kind) => crate::domain::naming::kind_of(&card.branch) == Some(kind.as_str()),
            Self::Area(area) => crate::domain::naming::area_of(&card.title).as_deref() == Some(area.as_str()),
            Self::Chain(chain) => card.chain() == chain,
            Self::Repo(repo) => card
                .repo
                .as_ref()
                .and_then(|path| path.file_name())
                .is_some_and(|name| name.to_string_lossy().to_lowercase().starts_with(repo.as_str())),
            Self::Is(state) => is_state(card, state),
        }
    }
}

/// `is:STATE` of CARD (a prefix of the state's name: `is:block`).
fn is_state(card: &Card, state: &str) -> bool {
    let states = [
        ("working", card.agents.busy),
        ("blocked", card.need() == Some(Need::Blocked)),
        ("review", card.need() == Some(Need::Review)),
        ("done", card.completion.done),
        ("unread", card.unread),
        ("draft", card.draft),
        ("archived", card.archived()),
        ("shipped", card.shipped()),
    ];

    states.iter().any(|(name, on)| *on && name.starts_with(state))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct AgentActivity {
    /// Live sessions.
    pub live: usize,
    /// An agent works (session running / starting, or a Claude transcript mid-turn).
    pub busy: bool,
    /// BUSY only by a monitor or background command: `monitoring…`, not `working…`.
    #[serde(default)]
    pub monitoring: bool,
    /// A question (an ask) waits on the owner: blocked, also while its turn runs.
    pub blocked: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Completion {
    /// Every agent on the thread reported done (0 turn since).
    #[serde(default)]
    pub done: bool,
    /// An agent finished a step, the next one waits on the owner (`set_status` review).
    #[serde(default)]
    pub review: bool,
    /// An agent reported blocked, or a flow gate stands: 0 goes on without the owner.
    #[serde(default)]
    pub waits: bool,
}

#[cfg(test)]
#[path = "thread_card_serialization_tests.rs"]
mod serialization_tests;

#[cfg(test)]
#[path = "thread_card_filter_tests.rs"]
mod filter_tests;

#[cfg(test)]
#[path = "thread_card_seen_tests.rs"]
mod seen_tests;
