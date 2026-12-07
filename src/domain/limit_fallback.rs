//! Fallback on limits: the usage key of an agent (its harness, `claude@work` on an account) has a
//! plan window at 100 % (`engine::limits`) → an agent on another key, with 0 full window, can
//! take over (replace-agent): another harness, or the same harness on another account.

use crate::engine::limits::Window;

/// A window at or above this % is full.
const FULL: f64 = 99.5;

/// Usage key HARNESS has a full window in WINDOWS.
pub(crate) fn full(windows: &[Window], harness: &str) -> bool {
    windows
        .iter()
        .any(|window| window.harness == harness && window.pct >= FULL)
}

/// The agent to take over from an agent on usage key HARNESS: the 1st of ROSTER ((name, key)) not
/// in MEMBERS, on another key with 0 full window in WINDOWS.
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
