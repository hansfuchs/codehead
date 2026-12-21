//! The harnesses' prompt cache as codehead sees it: warm while the last turn is younger than the cache's life.

/// From here a context counts as half full at least: each turn reads all of it, also in a 1M window.
pub(crate) const HEAVY_TOKENS: u64 = 150_000;

/// The window a harness compacts in by itself: at the model's own 1M window each turn re-reads up to 950k tokens.
pub(crate) const COMPACT_WINDOW: u64 = 200_000;

/// The room a compaction's summary takes below `COMPACT_WINDOW` (Codex fires at the limit itself).
pub(crate) const SUMMARY_ROOM: u64 = 30_000;

/// The share (%) a context of TOKENS counts for: SHARE, or half per `HEAVY_TOKENS`, the larger.
pub(crate) fn weighted_share(share: u64, tokens: u64) -> u64 {
    share.max(tokens * 50 / HEAVY_TOKENS)
}

/// The cache life of HARNESS (ms). Claude Code asks for 1 h; others: the providers' default of 5 min (unverified).
pub(crate) fn ttl_ms(harness: &str) -> u64 {
    if crate::engine::accounts::harness_of_key(harness) == "claude" {
        3_600_000
    } else {
        300_000
    }
}

/// The cache of HARNESS whose last turn ended at LAST (unix ms; 0: never) is warm at NOW.
pub(crate) fn warm(harness: &str, last: u64, now: u64) -> bool {
    last > 0 && now.saturating_sub(last) < ttl_ms(harness)
}

/// `cache warm · 52 min left` / `cache cold · idle 74 min`; 0 turn yet: empty.
pub(crate) fn label(harness: &str, last: u64, now: u64) -> String {
    if last == 0 {
        return String::new();
    }

    let idle = now.saturating_sub(last);

    if warm(harness, last, now) {
        format!("cache warm · {} min left", (ttl_ms(harness) - idle).div_ceil(60_000))
    } else {
        format!("cache cold · idle {} min", idle / 60_000)
    }
}

#[cfg(test)]
#[path = "cache_tests.rs"]
mod tests;
