use super::*;

fn window(harness: &str, pct: f64) -> Window {
    Window {
        harness: harness.into(),
        label: "five_hour".into(),
        pct,
        resets: None,
        seen: None,
        usd_per_pct: None,
    }
}

fn roster() -> Vec<(String, String)> {
    [
        ("ada", "claude"),
        ("bea", "claude/opus"),
        ("cy", "codex"),
        ("dot", "opencode"),
    ]
    .iter()
    .map(|(name, harness)| ((*name).to_string(), (*harness).to_string()))
    .collect()
}

#[test]
fn a_full_harness_falls_back_to_an_agent_on_a_free_one() {
    let windows = [window("claude", 100.0), window("codex", 40.0)];

    assert!(full(&windows, "claude"));
    assert!(!full(&windows, "codex"));

    let pick = fallback(&roster(), &["ada".into()], "claude", &windows);

    assert_eq!(pick.as_deref(), Some("cy"));
}

#[test]
fn members_and_full_harnesses_are_skipped() {
    let windows = [window("claude", 100.0), window("codex", 99.6)];

    let pick = fallback(&roster(), &["ada".into()], "claude/opus", &windows);

    assert_eq!(pick.as_deref(), Some("dot"));
    assert_eq!(
        fallback(&roster(), &["ada".into(), "dot".into()], "claude", &windows),
        None
    );
}

#[test]
fn a_full_account_falls_back_to_the_same_harness_on_another_account() {
    let roster: Vec<(String, String)> = [("ada", "claude@work"), ("bea", "claude"), ("cy", "claude@home")]
        .iter()
        .map(|(name, key)| ((*name).to_string(), (*key).to_string()))
        .collect();
    let windows = [window("claude@work", 100.0), window("claude", 100.0)];

    let pick = fallback(&roster, &["ada".into()], "claude@work", &windows);

    assert!(full(&windows, "claude@work"));
    assert!(!full(&windows, "claude@home"));
    assert_eq!(pick.as_deref(), Some("cy"));
}
