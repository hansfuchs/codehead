//! Thread records under `<data>/threads/<id>/`:
//! - `thread.json`: title, task, dir, branch, members, harness session per agent, state.
//! - `events.jsonl`: 1 JSON event per line, append only. The host is the only writer; any
//!   process reads it (the view tails it by byte offset).

use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{data_dir, now_ms, write_atomic};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Thread {
    pub id: String,
    pub title: String,
    /// The first message, as the owner wrote it.
    #[serde(default)]
    pub task: String,
    /// Where the agents work.
    pub dir: String,
    /// Linked git worktree codehead made for the thread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// 1st port of the thread's block of 10 (worktree threads): $`CODEHEAD_PORT`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// The worktree's setup script: `pending` (the host runs it before the 1st turn), `done`,
    /// `failed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<String>,
    /// A thread on main / master in an existing checkout: the host pulls (`git pull --ff-only`)
    /// before the 1st turn; false once done.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pull: bool,
    /// A new thread's linked worktree on this branch: the host makes it (`git fetch`, `git
    /// worktree add`, local files, port) before the 1st turn; None once done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree_pending: Option<String>,
    /// The tip of the branch an archive deleted (`threads::archive`): an unarchive makes the
    /// branch on it again (while git still has the commit).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived_tip: Option<String>,
    /// The commit the worktree started from: its teardown and resume scripts come from there,
    /// never from a branch an agent can move.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_commit: Option<String>,
    /// The task goes to the agents when the host starts (the UI never waits for a host): false
    /// once the host logged it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kickoff: bool,
    /// The thread this one comes from: `> handoff` (goes on) or `> branch` (forked).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// How the thread comes from PARENT: `handoff` or `branch` (`lineage`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relation: Option<String>,
    /// The root's id of the thread's chain, copied down. None: a root, or an older thread
    /// (`lineage::chain_of` walks PARENT).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chain: Option<String>,
    /// A sub-thread (`>sub`): the thread it runs for. 0 history of it, same checkout; it reports
    /// to it and goes when its agents are done. Thread lists leave it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<String>,
    /// The running sub-threads of this thread (ids): its agents' messages wait while any runs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kids: Vec<String>,
    /// `open`, `done` or `archived` (0 worktree: `threads::archive` removed it and its branch;
    /// `worktree_pending` holds the branch for the next host start).
    #[serde(default = "open")]
    pub state: String,
    /// The thread's repo (main checkout), set by the owner (edit form) or by an archive: it wins
    /// over the repo of DIR / WORKTREE. None: the repo of DIR / WORKTREE.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    /// Projects of the thread's repo (slugs, `projects.rs`): 0..n.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<String>,
    #[serde(flatten)]
    pub owner_choices: OwnerChoices,
    pub created: u64,
    pub updated: u64,
    /// Agents on the thread, lead first: an owner message without @name goes to the lead.
    #[serde(default)]
    pub agents: Vec<String>,
    /// Harness session id per agent: the next session of the agent resumes it.
    #[serde(default)]
    pub sessions: BTreeMap<String, String>,
    /// Per agent: the summary of its compacted session (`> compact` by restart), for its next
    /// message.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub carry: BTreeMap<String, String>,
    /// Agents whose next session forks its resumed one (a branched thread): the original thread
    /// keeps its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fork: Vec<String>,
    /// Agents stopped on a usage limit: the time (unix ms) the host resumes each.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub resume: BTreeMap<String, u64>,
    /// More checkouts the thread works in (other repos, other worktrees): the agents' edits
    /// there add them. The 1st checkout: DIR / WORKTREE / BRANCH.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checkouts: Vec<Checkout>,
    /// CHECKOUTS checked against the edits in the thread's events (`checkouts::prune`): older
    /// versions added a checkout per `cd DIR` / `git -C DIR`, reads too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub checkouts_pruned: bool,
    /// The sandbox tier the thread's host started with (`infra::sandbox::Tier`): a later change
    /// of the setting never moves a running thread to another box.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandbox: Option<String>,
    /// `sandbox = "container"`: the image the setup made (`docker commit`), the harnesses start
    /// from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup_image: Option<String>,
    /// The thread's host runs on another box (`engine::remote`): where, how its code gets there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<super::remote::Remote>,
    /// The owner's sandbox access of the thread, on top of the defaults of the settings.
    #[serde(default, skip_serializing_if = "crate::domain::sandbox_access::Access::is_empty")]
    pub access: crate::domain::sandbox_access::Access,
    /// Agents the owner let out of the sandbox for this thread (`>sandbox`): their sessions run
    /// 0 sandbox. Only the owner sets it: 0 agent op, and inside the sandbox the thread records
    /// are read only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unsandboxed: Vec<String>,
    /// The flow of each agent (`flows::run`): agent → its flow. Read it with `flow_map` /
    /// `flow_of`, write it with `set_flow`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub flows: BTreeMap<String, super::flows::run::FlowState>,
    /// The thread's 1 flow of older codehead versions: the lead's. `set_flow` keeps it equal to
    /// the lead's entry of FLOWS (an older version reads it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow: Option<super::flows::run::FlowState>,
}

/// A checkout of a thread: its dir (a git toplevel), its branch when added.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Checkout {
    pub dir: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

fn open() -> String {
    "open".into()
}

/// ID names 1 dir: letters, digits, `-`, `_`, `~`, `.` (never `.` or `..` alone, never a `/`).
pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('.')
        && id
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || matches!(letter, '-' | '_' | '~' | '.'))
}

pub(crate) fn threads_dir() -> PathBuf {
    data_dir().join("threads")
}

pub(crate) fn thread_dir(id: &str) -> PathBuf {
    // an id from a request (`../x`, `/home/u`): never a path outside the threads
    let id = if valid_id(id) { id } else { "~invalid" };

    // a pull request's review state (the merge tab's changes): beside the threads, never one
    match id.strip_prefix("pr~") {
        Some(key) => data_dir().join("prs").join(key),
        None => threads_dir().join(id),
    }
}

pub(crate) fn events_path(id: &str) -> PathBuf {
    thread_dir(id).join("events.jsonl")
}

impl Thread {
    pub(crate) fn new(title: &str, task: &str, dir: &Path, agents: Vec<String>) -> Thread {
        let now = now_ms();

        Thread {
            id: super::new_id(),
            title: title.to_string(),
            task: task.to_string(),
            dir: dir.display().to_string(),
            state: open(),
            created: now,
            updated: now,
            agents,
            ..Default::default()
        }
    }

    pub(crate) fn lead(&self) -> Option<&str> {
        self.agents.first().map(String::as_str)
    }

    /// The flow of each agent: FLOWS, + an older version's thread flow as the lead's.
    pub(crate) fn flow_map(&self) -> BTreeMap<String, super::flows::run::FlowState> {
        let mut flows = self.flows.clone();

        if let (Some(flow), Some(lead)) = (&self.flow, self.lead()) {
            flows.entry(lead.to_string()).or_insert_with(|| flow.clone());
        }

        flows
    }

    /// The flow of AGENT.
    pub(crate) fn flow_of(&self, agent: &str) -> Option<super::flows::run::FlowState> {
        self.flow_map().remove(agent)
    }

    /// Agent OLD is NEW now: its place, its session, its flow (an older thread's 1 flow: moved in
    /// first).
    pub(crate) fn rename_agent(&mut self, old: &str, new: &str) {
        let flow = self.flow_of(old);

        self.set_flow(old, None);

        for name in self.agents.iter_mut().filter(|agent| *agent == old) {
            *name = new.to_string();
        }

        if let Some(session) = self.sessions.remove(old) {
            self.sessions.insert(new.to_string(), session);
        }

        if self.outside_sandbox(old) {
            self.set_outside_sandbox(old, false);
            self.set_outside_sandbox(new, true);
        }

        if flow.is_some() {
            self.set_flow(new, flow);
        }
    }

    /// AGENT's flow is FLOW (None: 0 flow). The old thread flow moves into FLOWS first.
    pub(crate) fn set_flow(&mut self, agent: &str, flow: Option<super::flows::run::FlowState>) {
        self.flows = self.flow_map();

        match flow {
            Some(flow) => self.flows.insert(agent.to_string(), flow),
            None => self.flows.remove(agent),
        };

        self.flow = self.lead().and_then(|lead| self.flows.get(lead)).cloned();
    }

    /// The owner let AGENT out of the sandbox for this thread (`>sandbox`).
    pub(crate) fn outside_sandbox(&self, agent: &str) -> bool {
        self.unsandboxed.iter().any(|name| name == agent)
    }

    /// AGENT runs out of the sandbox for this thread (OUT), or back in it.
    pub(crate) fn set_outside_sandbox(&mut self, agent: &str, out: bool) {
        self.unsandboxed.retain(|name| name != agent);

        if out {
            self.unsandboxed.push(agent.to_string());
        }
    }

    /// Where the agents work: the worktree, else the dir.
    pub(crate) fn work_dir(&self) -> PathBuf {
        PathBuf::from(self.worktree.as_deref().unwrap_or(&self.dir))
    }

    /// The thread moves to a new worktree of REPO (main checkout) on BRANCH: the host makes it
    /// (`worktree_pending`), like a new thread's. Its own worktree so far stays, as an added
    /// checkout (its archive takes it along); another work dir ($HOME, a main checkout): 0 trace.
    pub(crate) fn relocate(&mut self, repo: &str, branch: &str) {
        let old = self
            .worktree
            .clone()
            .filter(|dir| Path::new(dir).is_dir())
            .map(|dir| Checkout {
                dir,
                branch: self.branch.clone(),
            });

        self.dir = repo.to_string();
        self.repo = Some(repo.to_string());
        self.worktree = None;
        self.worktree_pending = Some(branch.to_string());
        self.branch = Some(branch.to_string());

        // the old worktree's: the new one gets its own port block, setup and base
        self.port = None;
        self.setup = None;
        self.setup_image = None;
        self.base_commit = None;
        self.pull = false;

        if let Some(old) = old {
            self.add_checkout(old);
        }
    }

    /// Every checkout of the thread: the work dir first, then the added ones (0 dupes).
    pub(crate) fn all_checkouts(&self) -> Vec<Checkout> {
        let mut checkouts = vec![Checkout {
            dir: self.work_dir().display().to_string(),
            branch: self.branch.clone(),
        }];

        for checkout in &self.checkouts {
            append_checkout(&mut checkouts, checkout);
        }

        checkouts
    }

    /// Add checkout CHECKOUT (a dir the thread has: 0 change). True: added.
    pub(crate) fn add_checkout(&mut self, checkout: Checkout) -> bool {
        if self.all_checkouts().iter().any(|known| known.dir == checkout.dir) {
            return false;
        }

        self.checkouts.push(checkout);
        true
    }

    pub(crate) fn save(&self) -> Result<(), String> {
        let path = thread_dir(&self.id).join("thread.json");
        let text = serde_json::to_vec_pretty(self).map_err(|error| error.to_string())?;

        write_atomic(&path, &text).map_err(|error| format!("{}: {error}", path.display()))
    }

    /// `save` with 0 fsync: the 1st save of a new thread on the UI thread (an fsync takes 8 ms
    /// and more); the host's next save makes it durable.
    pub(crate) fn save_quick(&self) -> Result<(), String> {
        let path = thread_dir(&self.id).join("thread.json");
        let text = serde_json::to_vec_pretty(self).map_err(|error| error.to_string())?;

        super::write_quick(&path, &text).map_err(|error| format!("{}: {error}", path.display()))
    }
}

fn append_checkout(checkouts: &mut Vec<Checkout>, checkout: &Checkout) {
    if !checkouts.iter().any(|known| known.dir == checkout.dir) {
        checkouts.push(checkout.clone());
    }
}

/// Thread ID of threads dir DIR (exact id, 0 prefix match).
pub(crate) fn load_in(dir: &Path, id: &str) -> Option<Thread> {
    serde_json::from_slice(&std::fs::read(dir.join(id).join("thread.json")).ok()?).ok()
}

/// Thread ID (full id, or a unique prefix).
pub(crate) fn load(id: &str) -> Option<Thread> {
    let exact = thread_dir(id).join("thread.json");

    let path = if exact.is_file() {
        exact
    } else {
        let mut hits = std::fs::read_dir(threads_dir())
            .ok()?
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().starts_with(id))
            .map(|entry| entry.path().join("thread.json"));
        let first = hits.next()?;

        if hits.next().is_some() {
            return None;
        }

        first
    };

    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// Change thread ID: read, CHANGE, write, under the thread's `flock` (host, views and the CLI write
/// `thread.json`: 0 lost updates).
pub(crate) fn update(id: &str, change: impl FnOnce(&mut Thread)) -> Result<Thread, String> {
    let full = load(id).ok_or_else(|| format!("no thread {id}"))?.id;
    let lock = thread_dir(&full).join("thread.lock");

    super::locked(&lock, || {
        let mut thread = load(&full).ok_or_else(|| format!("no thread {id}"))?;

        change(&mut thread);
        thread.updated = now_ms();
        thread.save()?;
        Ok(thread)
    })
    .map_err(|error| format!("{}: {error}", lock.display()))?
}

/// The thread updated last, by its thread.json's time (1 parse, not 1 per thread).
pub(crate) fn latest() -> Option<Thread> {
    let rd = std::fs::read_dir(threads_dir()).ok()?;
    let mut by_time: Vec<(std::time::SystemTime, PathBuf)> = rd
        .flatten()
        .map(|entry| entry.path().join("thread.json"))
        .filter_map(|path| Some((std::fs::metadata(&path).ok()?.modified().ok()?, path)))
        .collect();

    by_time.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));

    // the newest that is no sub-thread (a running sub-thread writes its thread.json often), not
    // archived (an archive writes its thread.json last)
    by_time
        .iter()
        .filter_map(|(_, path)| serde_json::from_slice::<Thread>(&std::fs::read(path).ok()?).ok())
        .find(|thread| thread.of.is_none() && thread.state != "archived")
}

/// Every thread, newest activity first.
pub(crate) fn all() -> Vec<Thread> {
    all_in(&threads_dir())
}

/// Every thread record, sub-threads too, in 0 order.
pub(crate) fn records() -> Vec<Thread> {
    records_in(&threads_dir())
}

fn records_in(dir: &Path) -> Vec<Thread> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };

    // 140 `thread.json` parses 1 by 1: 11 ms at the 1st read of a process
    let dirs: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();

    crate::infra::background::par_map(&dirs, |dir| record(dir))
        .into_iter()
        .flatten()
        .collect()
}

/// The thread record in DIR, parsed once per `thread.json` content (`memo_of_file`): the card
/// reads list every thread each second while agents work.
fn record(dir: &Path) -> Option<Thread> {
    static KNOWN: std::sync::LazyLock<FileMemo<Option<Thread>>> = std::sync::LazyLock::new(Default::default);

    memo_of_file(&KNOWN, dir.join("thread.json"), |path, _| {
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
    })
    .flatten()
}

/// `all` of the threads dir DIR (tests: a temp dir).
pub(crate) fn all_in(dir: &Path) -> Vec<Thread> {
    let mut threads: Vec<Thread> = records_in(dir)
        .into_iter()
        // sub-threads: shown in the thread they run for, 0 row of their own
        .filter(|thread: &Thread| thread.of.is_none())
        .collect();

    threads.sort_by_key(|thread: &Thread| std::cmp::Reverse(thread.updated));
    threads
}

/// A copy of thread ID: same members, dir and events; each agent's next session forks the
/// session it resumes. Returns the new thread.
pub(crate) fn fork(id: &str) -> Result<Thread, String> {
    let old = load(id).ok_or_else(|| format!("no thread {id}"))?;
    let now = now_ms();
    let thread = Thread {
        id: super::new_id(),
        title: format!("{} (branch)", old.title.lines().next().unwrap_or_default()),
        created: now,
        updated: now,
        state: open(),
        fork: old.sessions.keys().cloned().collect(),
        parent: Some(old.id.clone()),
        relation: Some(crate::domain::lineage::BRANCH.into()),
        chain: Some(crate::domain::lineage::chain_of(&old)),
        // the owner let agents out for that thread only: a copy starts in the sandbox again
        unsandboxed: Vec::new(),
        ..old.clone()
    };

    thread.save()?;
    let from = events_path(&old.id);

    if from.is_file() {
        std::fs::copy(&from, events_path(&thread.id)).map_err(|error| format!("{}: {error}", from.display()))?;
    }

    Ok(thread)
}

/// Remove thread ID with its events.
pub(crate) fn delete(id: &str) -> Result<(), String> {
    let dir = thread_dir(id);

    if !dir.join("thread.json").is_file() {
        return Err(format!("no thread {id}"));
    }

    // a provider's box goes with its thread
    if let Some(thread) = load(id) {
        super::remote::forget(&thread);
    }

    std::fs::remove_dir_all(&dir).map_err(|error| format!("{}: {error}", dir.display()))
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;

mod kind;
pub(crate) mod log_migration;
mod mark;
mod output_cap;
mod store_events;
pub(crate) use kind::{Kind, MovedRef, guard_headline, later_headline, refs_headline};
pub(crate) use mark::{Mark, MarkState};
pub(crate) use output_cap::{cap_output, output_bytes};
pub(crate) use store_events::*;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct OwnerChoices {
    /// The owner picked PROJECTS (new form, edit form): the agents' `set_projects` leaves them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub projects_set: bool,
    /// The owner wrote the title (new form, edit form): the agents' `set_title` leaves it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub title_set: bool,
    /// The owner's status of the thread (`threads::mark`): it wins over the derived one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<Mark>,
}
