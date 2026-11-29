use super::*;

const MIN: u64 = 60_000;

/// Claude Code's cache lives 1 h, the others' 5 min; 0 turn: 0 cache.
#[test]
fn the_cache_is_warm_within_its_life() {
    let now = 1_000 * MIN;

    assert!(warm("claude", now - 50 * MIN, now));
    assert!(!warm("claude", now - 61 * MIN, now));
    assert!(warm("codex", now - 4 * MIN, now));
    assert!(!warm("codex", now - 6 * MIN, now));
    assert!(!warm("claude", 0, now));
}

#[test]
fn the_label_says_the_time_left_or_the_idle_time() {
    let now = 1_000 * MIN;

    assert_eq!(label("claude", now - 8 * MIN, now), "cache warm · 52 min left");
    assert_eq!(label("claude", now - 74 * MIN, now), "cache cold · idle 74 min");
    assert_eq!(label("claude", 0, now), "");
}

/// 150k tokens on a 1M window count as half full: the compaction and the cold hint come at
/// 150k, not at 500k.
#[test]
fn a_big_context_counts_half_full_at_least() {
    assert_eq!(super::weighted_share(15, 150_000), 50);
    assert_eq!(super::weighted_share(70, 140_000), 70);
    assert_eq!(super::weighted_share(30, 300_000), 100);
}
