//! The owner's time on a thread, from its log: how long each agent turn waited for the owner's
//! next message (a review, an answer). Shown next to the tokens (`> tokens`): an agent's cost
//! is tokens and the owner's attention.

use crate::engine::store::{Event, Kind};

/// A wait longer than this is a break, not a review: it counts as this long.
const WAIT_CAP_MS: u64 = 30 * 60 * 1000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct OwnerTime {
    /// Owner messages that answered a turn end.
    pub replies: u64,
    /// Their waits summed (each at most `WAIT_CAP_MS`).
    pub total_ms: u64,
    pub median_ms: u64,
}

/// The owner's replies in EVENTS: each owner message after the last turn end before it.
pub(crate) fn of(events: &[Event]) -> OwnerTime {
    let mut last_end = None;
    let mut waits = Vec::new();

    for event in events {
        match &event.kind {
            Kind::TurnEnd { .. } => last_end = Some(event.ts),
            Kind::Prompt { from, .. } if from == "owner" => {
                waits.extend(
                    last_end
                        .take()
                        .map(|ended| event.ts.saturating_sub(ended).min(WAIT_CAP_MS)),
                );
            }
            _ => {}
        }
    }

    waits.sort_unstable();

    OwnerTime {
        replies: waits.len() as u64,
        total_ms: waits.iter().sum(),
        median_ms: median(&waits),
    }
}

/// The median of SORTED: the middle one, or the mean of the middle 2.
fn median(sorted: &[u64]) -> u64 {
    let middle = sorted.len() / 2;

    match sorted.len() {
        0 => 0,
        count if count % 2 == 1 => sorted[middle],
        _ => u64::midpoint(sorted[middle - 1], sorted[middle]),
    }
}

/// `owner: 12 replies · 41 min · median 2 min after a turn end`; 0 reply: empty.
pub(crate) fn line(time: OwnerTime) -> String {
    if time.replies == 0 {
        return String::new();
    }

    let minutes = |ms: u64| ms.div_ceil(60_000);

    format!(
        "owner: {} replies · {} min · median {} min after a turn end (a wait counts 30 min at most)\n",
        time.replies,
        minutes(time.total_ms),
        minutes(time.median_ms)
    )
}

#[cfg(test)]
#[path = "owner_time_tests.rs"]
mod tests;
