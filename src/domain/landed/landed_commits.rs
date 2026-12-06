//! The commits codehead made for a thread (a changes-view commit, a ship): their ids in
//! `<thread dir>/commits.json`. A thread on main landed with 1 of them on HEAD, whatever its
//! files (`landed_main`). A commit in a terminal or by an agent: 0 record, its files decide.

use std::path::Path;

/// Ids kept per thread.
const MAX_COMMITS: usize = 256;

fn path(threads_dir: &Path, id: &str) -> std::path::PathBuf {
    threads_dir.join(id).join("commits.json")
}

/// The commits codehead made for thread ID in threads dir THREADS.
pub(super) fn own_commits(threads: &Path, id: &str) -> Vec<String> {
    crate::engine::read_record(&path(threads, id))
}

/// Codehead committed for thread ID in DIR just now: HEAD's id goes in the thread's record, the
/// thread's state is read again.
pub(crate) fn own_commit(id: &str, dir: &Path) {
    let Some(oid) = crate::infra::git::line(dir, &["rev-parse", "HEAD"]) else {
        return;
    };

    let threads_dir = crate::engine::store::threads_dir();
    let mut commits = own_commits(&threads_dir, id);

    if commits.contains(&oid) {
        return;
    }

    commits.push(oid);
    let count = commits.len();

    commits.drain(..count.saturating_sub(MAX_COMMITS));

    if let Ok(bytes) = serde_json::to_vec(&commits) {
        let _ = crate::engine::write_atomic(&path(&threads_dir, id), &bytes);
    }

    super::refresh(id);
}
