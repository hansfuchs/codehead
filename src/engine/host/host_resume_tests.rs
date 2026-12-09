use super::resume::{CUT_NOTE, retry_allowed};
use super::*;

#[test]
fn the_resume_time_comes_from_the_reset_in_the_error() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    // 0 limits file in the test data dir: the error's `resets 1:50pm`
    let now = crate::engine::now_ms();
    let at = resume_at(
        "You've hit your 5-hour limit · resets 1:50pm (Europe/Berlin)",
        now,
        "claude",
    );

    assert!(at > now && at <= now + 86_400_000 + 60_000, "{at} {now}");
    assert_eq!(crate::domain::chat::clock(at - 60_000), "13:50");

    // 0 reset in the text: 30 min (+ 1)
    assert_eq!(resume_at("usage limit reached", now, "codex"), now + 31 * 60_000);

    drop(env_lock);
}

#[test]
fn a_cut_turn_resumes_once_fresh_never_after_its_own_retry() {
    let prompt = |from: &str, text: &str| {
        store::Event::new(
            None,
            Kind::Prompt {
                from: from.into(),
                to: vec!["ada".into()],
                text: text.into(),
            },
        )
    };

    let start = || store::Event::new(Some("ada"), Kind::TurnStart);
    let mut events = vec![prompt("owner", "fix the bug"), start()];
    let now = crate::engine::now_ms();

    let first = retry_allowed("ada", &events, now);
    let stale = retry_allowed("ada", &events, now + 31 * 60_000);

    events.extend([prompt("codehead", CUT_NOTE), start()]);
    let second = retry_allowed("ada", &events, now);

    events.extend([prompt("owner", "go on"), start()]);
    let third = retry_allowed("ada", &events, now);

    assert!(first);
    assert!(!stale);
    assert!(!second);
    assert!(third);
}
