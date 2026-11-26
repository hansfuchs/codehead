//! The harnesses' prompt cache as codehead sees it: warm while the last turn is younger than the
//! cache's life. A cold cache re-writes the whole context at the write price on the next turn
//! (1.25x-2x input, against 0.05-0.1x for a read): a big context is cheap only while warm.

/// The cache life of HARNESS (ms). Claude Code: 1 h (its requests ask for the 1 h cache);
/// others: 5 min (the providers' default; unverified per agent).
pub(crate) fn ttl_ms(harness: &str) -> u64 {
    if harness.split('/').next() == Some("claude") {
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
