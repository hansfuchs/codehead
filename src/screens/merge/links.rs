//! The PR links of a thread's log; only the PRs GitHub knows get a tab, as a log also has example links.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use crate::infra::gh::PrRef;

/// LINKS without the PRs that are not on GitHub. 0 answer from EXISTS: the link stays, the next read asks again.
pub(super) fn real(links: &[PrRef], exists: &dyn Fn(&PrRef) -> Result<bool, String>) -> Vec<PrRef> {
    static KNOWN: OnceLock<Mutex<HashMap<PrRef, bool>>> = OnceLock::new();

    let known = KNOWN.get_or_init(Mutex::default);

    links
        .iter()
        .filter(|link| {
            let answer = known.lock().ok().and_then(|known| known.get(*link).copied());

            answer.unwrap_or_else(|| ask(known, link, exists))
        })
        .cloned()
        .collect()
}

fn ask(known: &Mutex<HashMap<PrRef, bool>>, link: &PrRef, exists: &dyn Fn(&PrRef) -> Result<bool, String>) -> bool {
    let Ok(answer) = exists(link) else {
        return true;
    };

    if let Ok(mut known) = known.lock() {
        known.insert(link.clone(), answer);
    }

    answer
}

#[cfg(test)]
#[path = "merge_links_tests.rs"]
mod tests;
