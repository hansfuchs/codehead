//! The harnesses' prompt cache as codehead sees it: warm while the last turn is younger than the
//! cache's life. A cold cache re-writes the whole context at the write price on the next turn
//! (1.25x-2x input, against 0.05-0.1x for a read): a big context is cheap only while warm.

/// A context this big costs on each turn like a full window does (a read of it all; a re-write
/// after a gap): the compaction and the cold hint count it half full at least. Logs of 240
/// turns: 101 ran above 200k tokens on 1M windows and took 86 % of the cache reads, while a 50 %
/// share (500k) was reached 11 times.
pub(crate) const HEAVY_TOKENS: u64 = 150_000;

/// The window a harness compacts in by itself (Claude Code `CLAUDE_CODE_AUTO_COMPACT_WINDOW`,
/// Codex `model_auto_compact_token_limit` less its summary room). The harnesses' default is the
/// model's window: on 1M, Claude Code compacted past 950k tokens, each turn re-read all of it.
pub(crate) const COMPACT_WINDOW: u64 = 200_000;

/// The room a compaction's summary takes below `COMPACT_WINDOW` (Codex fires at the limit itself).
pub(crate) const SUMMARY_ROOM: u64 = 30_000;

/// The share (%) the compaction and the cold hint count for a context of TOKENS at SHARE (%) of
/// its window: SHARE, or half per `HEAVY_TOKENS`, the larger.
pub(crate) fn weighted_share(share: u64, tokens: u64) -> u64 {
    share.max(tokens * 50 / HEAVY_TOKENS)
}

/// The cache life of HARNESS (ms). Claude Code: 1 h (its requests ask for the 1 h cache);
/// others: 5 min (the providers' default; unverified per agent).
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
