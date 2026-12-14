//! Thread lineage: `> handoff` (goes on: same worktree, fresh sessions) and `> branch` (forked
//! events and sessions) link a thread to its PARENT. The threads of 1 root form a chain: the
//! thread list shows it as 1 card, the thread view walks it (`[` `]`), and the MCP tool
//! `thread_read` lets an agent ask the chain's logs instead of carrying them.

use std::collections::{HashMap, HashSet};

use crate::engine::store::{self, Thread};

pub(crate) const HANDOFF: &str = "handoff";
pub(crate) const BRANCH: &str = "branch";

/// Log chars 1 `thread_read` answer reads (shared by its threads, the latest kept).
const READ_MAX: usize = 120_000;

/// Chars kept of each successful tool output (commands, file reads: the facts an answer quotes).
const OUTPUT_MAX: usize = 600;

const READ_SYSTEM: &str = "You answer a coding agent's question from the logs of earlier threads of its task. \
Exact facts only: file paths, commands, decisions and why, errors. Quote the logs where wording matters. \
The logs do not answer it: say `not in the logs`. Max. 250 words. Output only the answer.";

/// The root id of THREAD's chain: its `chain`, else the root up its parents (older threads),
/// else its own id.
pub(crate) fn chain_of(thread: &Thread) -> String {
    root(thread, store::load)
}

/// `chain_of` with LOOKUP for the parents (a list holds them already).
pub(crate) fn root(thread: &Thread, lookup: impl Fn(&str) -> Option<Thread>) -> String {
    if let Some(chain) = &thread.chain {
        return chain.clone();
    }

    let mut root = thread.id.clone();
    let mut up = thread.parent.clone();
    let mut seen = HashSet::from([thread.id.clone()]);

    while let Some(id) = up {
        // a parent cycle: 1 root for every thread of it
        if !seen.insert(id.clone()) {
            return seen.into_iter().min().unwrap_or(root);
        }

        // a deleted parent stays the root: its other children keep the same chain
        root.clone_from(&id);

        let Some(parent) = lookup(&id) else {
            break;
        };
        if let Some(chain) = parent.chain {
            return chain;
        }

        up = parent.parent;
    }

    root
}

/// How THREAD comes from its parent: `handoff`, `branch`; None: a root. Older threads: handoff.
pub(crate) fn relation_of(thread: &Thread) -> Option<&str> {
    thread.parent.as_ref()?;

    Some(thread.relation.as_deref().unwrap_or(HANDOFF))
}

/// The threads of THREAD's chain in ALL (THREAD too), oldest first. Sub-threads stay out.
pub(crate) fn members_in(all: &[Thread], thread: &Thread) -> Vec<Thread> {
    let by_id: HashMap<&str, &Thread> = all.iter().map(|other| (other.id.as_str(), other)).collect();
    let lookup = |id: &str| by_id.get(id).map(|found| (*found).clone());
    let chain = root(thread, lookup);
    let mut out: Vec<Thread> = all
        .iter()
        .filter(|other| other.of.is_none() && root(other, lookup) == chain)
        .cloned()
        .collect();

    if !out.iter().any(|other| other.id == thread.id) {
        out.push(thread.clone());
    }

    out.sort_by_key(|other| other.created);

    out
}

/// The threads of THREAD's chain (THREAD too), oldest first.
pub(crate) fn members(thread: &Thread) -> Vec<Thread> {
    members_in(&store::all(), thread)
}

/// `thread_read`: the side model answers QUESTION from the logs of TARGET (None: every other
/// thread of ID's chain). Blocking. A thread of another space: refused (`spaces::meet`).
pub(crate) fn read(id: &str, target: Option<&str>, question: &str) -> Result<String, String> {
    let thread = store::load(id).ok_or_else(|| format!("no thread {id}"))?;
    let meets = |other: &Thread| crate::domain::spaces::meet(thread.space.as_deref(), other.space.as_deref());

    if question.trim().is_empty() {
        return Err("question: what you need from the earlier threads".into());
    }

    let sources =
        match target.filter(|other| !other.is_empty()) {
            Some(other) => vec![store::load(other).filter(meets).ok_or_else(|| {
                format!("no thread {other} in this thread's space: a thread reads its own space only")
            })?],
            None => members(&thread)
                .into_iter()
                .filter(|other| other.id != id && meets(other))
                .collect(),
        };
    if sources.is_empty() {
        return Err("0 other threads in this thread's chain: give `id` only when the owner names a thread".into());
    }

    let prompt = format!("# Question\n\n{}\n\n{}", question.trim(), logs(&sources));
    let answer = super::handoff::ask(id, &thread.work_dir(), READ_SYSTEM, &prompt)?;
    let ids: Vec<&str> = sources.iter().map(|source| source.id.as_str()).collect();

    Ok(format!("{}\n\n(read: {})", answer.trim(), ids.join(", ")))
}

/// The logs of SOURCES, `READ_MAX` chars shared among them.
pub(crate) fn logs(sources: &[Thread]) -> String {
    let share = READ_MAX / sources.len().max(1);

    sources
        .iter()
        .map(|source| {
            // a branch's log starts with its parent's events (copied): its own only
            let since = if relation_of(source) == Some(BRANCH) {
                source.created
            } else {
                0
            };

            format!(
                "# Thread {} ({}{})\n{}",
                source.id,
                source.title.lines().next().unwrap_or_default(),
                relation_of(source).map_or_default(|relation| format!(", {relation}")),
                super::handoff::transcript_since(&source.id, since, share, OUTPUT_MAX)
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Max. threads 1 `thread_read` search lists.
const SEARCH_MAX: usize = 10;

/// The other threads of thread ID's repo whose messages match QUERY: 1 line per thread (id,
/// title, its best message), best first. 0 model call. Threads of another space: left out.
pub(crate) fn search(id: &str, query: &str) -> Result<String, String> {
    let thread = store::load(id).ok_or_else(|| format!("no thread {id}"))?;
    let repo = super::threads::repo_of_thread_store(&thread);

    let others: Vec<Thread> = store::all()
        .into_iter()
        .filter(|other| {
            other.id != id
                && crate::domain::spaces::meet(thread.space.as_deref(), other.space.as_deref())
                && super::threads::repo_of_thread_store(other) == repo
        })
        .collect();

    Ok(search_lines(&super::search::load_of(&others), query))
}

/// The `search` reply of MSGS for QUERY.
pub(crate) fn search_lines(msgs: &[super::search::Msg], query: &str) -> String {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut lines = Vec::new();

    for i in super::search::find(msgs, query) {
        let message = &msgs[i];
        if lines.len() == SEARCH_MAX || !seen.insert(message.thread.as_str()) {
            continue;
        }

        let (snippet, _) = super::search::snippet(message, query, 160);

        lines.push(format!(
            "- {} · {} · {}: {snippet}",
            message.thread, message.title, message.from
        ));
    }

    if lines.is_empty() {
        return format!("0 threads of this repo match `{query}`.");
    }

    format!(
        "{}\n\nAsk 1 of them: `thread_read` with its `id` and a `question`.",
        lines.join("\n")
    )
}

#[cfg(test)]
#[path = "lineage_tests.rs"]
mod tests;
