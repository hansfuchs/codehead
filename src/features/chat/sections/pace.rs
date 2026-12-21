//! How far a running call is, from how long the same command took before on the thread.

use super::row::clock_text;
use super::{Item, Run, Site};
use crate::features::chat::run::Call;

/// The fact of RUN's running call (`mostly takes 52s`, `longer than usual, it mostly takes 52s`)
/// and when it turns into the second one: the clock beside it ticks, the fact needs no redraw
/// until then.
pub(super) fn of(site: &Site<'_>, run: &Run) -> Option<(String, u64)> {
    let call = run.calls.iter().find(|call| call.running())?;
    let elapsed = crate::engine::now_ms().saturating_sub(call.start);
    let (fact, late) = pace(&took_before(site, call), elapsed)?;

    Some((fact, call.start + late))
}

/// How long the last 5 runs of CALL's command took.
fn took_before(site: &Site<'_>, call: &Call) -> Vec<u64> {
    // shortcut: the runs of this thread only, not of the project; keep times per project once
    // threads are short
    let calls = site.thread.items.iter().flat_map(|item| match item {
        Item::Run(run) => run.calls.as_slice(),
        _ => &[],
    });
    let took: Vec<u64> = calls
        .filter(|other| other.start < call.start && other.command() == call.command() && !other.running())
        .map(|other| other.end.saturating_sub(other.start))
        .collect();

    took[took.len().saturating_sub(5)..].to_vec()
}

/// What a run ELAPSED ms in can tell from how long its last runs TOOK (3 runs or more of
/// similar length, the longest at most twice the shortest), and from when it is late.
fn pace(took: &[u64], elapsed: u64) -> Option<(String, u64)> {
    let mut took = took.to_vec();

    took.sort_unstable();
    let (shortest, longest) = (*took.first()?, *took.last()?);
    if took.len() < 3 || longest > shortest * 2 {
        return None;
    }

    let usual = took[took.len() / 2];
    let late = usual + usual / 2;
    let mostly = format!("mostly takes {}", clock_text(usual));

    if elapsed > late {
        return Some((format!("longer than usual, it {mostly}"), 0));
    }

    Some((mostly, late))
}

#[cfg(test)]
#[path = "chat_sections_pace_tests.rs"]
mod tests;
