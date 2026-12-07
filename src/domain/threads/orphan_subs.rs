//! Sub-threads whose end never came (their parent's host died, the parent was archived or
//! deleted): 0 host watches them, 0 list shows them. They go at the start.

use super::{client, store};

/// The age a sub-thread needs before the sweep looks at it: a sub-thread in its start is in 0
/// parent's `kids` yet.
const YOUNG_MS: u64 = 10 * 60 * 1000;

/// The orphaned sub-threads (`orphans`) deleted, with what they left. How many.
pub(crate) fn sweep_orphan_subs() -> usize {
    let gone = orphans(&store::all(), crate::engine::now_ms());

    for id in &gone {
        super::delete_thread(id);
    }

    gone.len()
}

/// The ids among THREADS of sub-threads older than `YOUNG_MS` (NOW: ms) with 0 host whose parent
/// is gone, archived, or does not list them.
fn orphans(threads: &[store::Thread], now: u64) -> Vec<String> {
    threads
        .iter()
        .filter(|thread| now.saturating_sub(thread.created) > YOUNG_MS)
        .filter(|thread| {
            let Some(parent) = thread.of.as_deref() else {
                return false;
            };

            threads
                .iter()
                .find(|other| other.id == parent)
                .is_none_or(|other| other.state == "archived" || !other.kids.contains(&thread.id))
        })
        .filter(|thread| !client::alive(&thread.id))
        .map(|thread| thread.id.clone())
        .collect()
}

#[cfg(test)]
#[path = "orphan_subs_tests.rs"]
mod tests;
