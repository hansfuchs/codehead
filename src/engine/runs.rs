//! Background runs per thread (its checks, its benches): 1 at a time; a request during a run
//! asks for 1 more after it (with the names it asked for), never a 2nd run beside it.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

/// Thread → None: under way, 0 request since; Some(names): requested again, for NAMES too.
type Running = BTreeMap<String, Option<Vec<String>>>;

pub(crate) struct Runs(Mutex<Running>);

impl Runs {
    pub(crate) const fn new() -> Self {
        Self(Mutex::new(BTreeMap::new()))
    }

    fn lock(&self) -> MutexGuard<'_, Running> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// ID's rounds on a thread of their own: ROUND with NAMES, then again with the names asked
    /// for meanwhile, while requests come (ROUND skips what did not change). A run under way:
    /// NAMES join its next round. A panic in ROUND frees ID too.
    pub(crate) fn start(&'static self, id: &str, names: Vec<String>, round: impl FnMut(&[String]) + Send + 'static) {
        if !self.claim(id, names.clone()) {
            return;
        }

        let id = id.to_string();

        std::thread::spawn(move || self.rounds(&id, names, round));
    }

    fn rounds(&'static self, id: &str, mut names: Vec<String>, mut round: impl FnMut(&[String])) {
        let _free = Free(self, id.to_string());

        round(&names);

        while let Some(more) = self.again(id) {
            let new: Vec<String> = more.into_iter().filter(|name| !names.contains(name)).collect();

            names.extend(new);
            round(&names);
        }
    }

    /// True: ID was free, its run starts. False: 1 runs; NAMES join its next round.
    fn claim(&self, id: &str, names: Vec<String>) -> bool {
        let mut running = self.lock();

        if let Some(state) = running.get_mut(id) {
            state.get_or_insert_with(Vec::new).extend(names);
            return false;
        }

        running.insert(id.to_string(), None);
        true
    }

    /// ID's round ended: the names asked for meanwhile (Some), or None: 0 request since, its run
    /// is over (in the same lock: a request right after starts a new run).
    fn again(&self, id: &str) -> Option<Vec<String>> {
        let mut running = self.lock();
        let asked = running.get_mut(id).and_then(Option::take);

        if asked.is_none() {
            running.remove(id);
        }

        asked
    }
}

/// Frees its thread's run after a panic in a round (its end frees it in `again`).
struct Free(&'static Runs, String);

impl Drop for Free {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.lock().remove(&self.1);
        }
    }
}

#[cfg(test)]
#[path = "runs_tests.rs"]
mod tests;
