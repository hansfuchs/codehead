use super::*;
use std::path::Path;

use super::super::{KeyCode, KeyEvent, KeyModifiers};

#[test]
fn a_usage_limit_offers_an_agent_on_another_harness_and_its_prompt_row_replaces() {
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new("limittest-0001", Path::new("/tmp"), "t", tx);
    let now = crate::engine::now_ms();

    view.agents.members = vec!["ada".into()];
    view.agents.harness_of = vec![
        ("ada".into(), "claude".into()),
        ("bea".into(), "claude/opus".into()),
        ("cy".into(), "codex".into()),
    ];

    view.agents.roster = ["ada", "bea", "cy"]
        .map(|name| crate::domain::agents::Agent {
            name: name.into(),
            ..Default::default()
        })
        .into();

    let stopped = store::Event {
        ts: now,
        agent: Some("ada".into()),
        kind: store::Kind::Resume {
            at: now + 60_000,
            state: String::new(),
            sub: String::new(),
        },
    };

    offer_fallback(&mut view, &stopped);

    let toast = view.toast.take().map_or_else(String::new, |(text, _)| text);

    assert!(toast.contains("ctrl+. → r: @cy takes over"), "{toast}");
    assert_eq!(view.limit_offer, Some(("ada".into(), "cy".into())));

    offer_fallback(&mut view, &stopped);

    assert!(view.toast.is_none(), "once per pair");

    // ctrl+. → r: cy replaces ada, the offer goes
    view.key(KeyEvent::new(KeyCode::Char('.'), KeyModifiers::CONTROL));
    view.key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::NONE));

    assert_eq!(view.limit_offer, None);
}
