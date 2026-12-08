//! The state of a thread on a checkout with 0 task branch (the worker's part of `landed_main`):
//! its own files from its log's edit tools, else the record (shell only), its own commits, new
//! work after the landing.

use std::collections::BTreeSet;

use super::landed_main::{Commit, committed_since};
use super::{Co, Land, MainThread, Worker, canon, store};

/// Thread ID has a checkout on the default branch: its log counts for its state.
pub(super) fn on_main(id: &str, worker: &Worker) -> bool {
    worker.threads.get(id).is_some_and(|thread| {
        thread.state != "archived"
            && thread.all_checkouts().iter().any(|checkout| {
                worker
                    .cos
                    .get(&checkout.dir)
                    .is_some_and(|co| co.branch.is_none() && co.plain == Land::Main)
            })
    })
}

/// The state of thread ID on checkout CO with 0 task branch: 0 code; on main, or landed there.
/// Landed, then a new turn of an agent without a done report: on main again (new work).
pub(super) fn plain_land(co: &Co, id: &str, thread: &store::Thread, worker: &Worker) -> Land {
    if co.plain != Land::Main {
        return co.plain.clone();
    }

    worker.logs.borrow_mut().grow(&worker.threads_dir, id);
    let log = worker.logs.borrow().of(id);
    let activity = crate::domain::thread_card::last_item(id)
        .unwrap_or(0)
        .max(thread.updated);

    // the record of a shared checkout holds what other threads wrote meanwhile: the edit tools first
    let own = log.own(&co.top).or_else(|| recorded(co, id, thread));
    let commits = super::landed_commits::own_commits(&worker.threads_dir, id);
    let on_main = MainThread {
        created: thread.created,
        activity,
        own: own.as_ref(),
        commits: &commits,
    };

    let (land, landed) = co.main.land(&on_main, || commits_since(co, id, thread.created, worker));

    if land == Land::Landed && log.reopened(landed) {
        Land::Main
    } else {
        land
    }
}

/// The record of the files thread ID's agents changed (`engine::edits`): it holds the work dir's
/// checkout only. None: another checkout, 0 record.
fn recorded(co: &Co, id: &str, thread: &store::Thread) -> Option<BTreeSet<String>> {
    if !canon(&thread.work_dir()).starts_with(&co.top) {
        return None;
    }

    crate::engine::edits::own_paths(id).map(|paths| paths.into_keys().collect())
}

/// The commits on CO's HEAD since thread ID's start at CREATED: read once per HEAD.
fn commits_since(co: &Co, id: &str, created: u64, worker: &Worker) -> Vec<Commit> {
    let mut cache = worker.committed.borrow_mut();

    if let Some((oid, commits)) = cache.get(id)
        && *oid == co.main.oid
    {
        return commits.clone();
    }

    let commits = committed_since(&co.top, created);

    // 1 entry per thread on main: only the size needs a cap
    if cache.len() > 4096 {
        cache.clear();
    }

    cache.insert(id.to_string(), (co.main.oid.clone(), commits.clone()));

    commits
}
