//! Fallback on limits: an agent's harness has a plan window at 100 % (`engine::limits`) → an
//! agent on another harness, with 0 full window, can take over (replace-agent).

use crate::engine::limits::Window;

/// A window at or above this % is full.
const FULL: f64 = 99.5;

/// HARNESS has a full window in WINDOWS.
pub(crate) fn full(windows: &[Window], harness: &str) -> bool {
    windows
        .iter()
        .any(|window| window.harness == harness && window.pct >= FULL)
}

/// The agent to take over from an agent on HARNESS: the 1st of ROSTER ((name, harness)) not in
/// MEMBERS, on another harness with 0 full window in WINDOWS.
pub(crate) fn fallback(
    roster: &[(String, String)],
    members: &[String],
    harness: &str,
    windows: &[Window],
) -> Option<String> {
    let base = |text: &str| text.split('/').next().unwrap_or_default().to_string();
    let harness = base(harness);

    roster
        .iter()
        .filter(|(name, _)| !members.contains(name))
        .find(|(_, other)| base(other) != harness && !full(windows, &base(other)))
        .map(|(name, _)| name.clone())
}

#[cfg(test)]
#[path = "limit_fallback_tests.rs"]
mod tests;
