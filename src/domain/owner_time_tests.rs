use super::*;

fn event(ts: u64, kind: Kind) -> Event {
    Event {
        ts,
        ..Event::new(None, kind)
    }
}

fn prompt(from: &str) -> Kind {
    Kind::Prompt {
        from: from.into(),
        to: vec!["ada".into()],
        text: "go".into(),
    }
}

fn turn_end() -> Kind {
    crate::engine::harness::TurnUse::default().turn_end(0.0, 0, 0, None)
}

/// Each owner message after a turn end counts once; an agent's message and a 2nd owner message
/// count for 0; a 2 h break counts 30 min.
#[test]
fn owner_waits_after_turn_ends() {
    let minute = 60_000;
    let events = [
        event(0, prompt("owner")),
        event(10 * minute, turn_end()),
        event(12 * minute, prompt("owner")),
        event(13 * minute, prompt("owner")),
        event(20 * minute, turn_end()),
        event(21 * minute, prompt("DNA")),
        event(140 * minute, prompt("owner")),
    ];

    let time = of(&events);

    assert_eq!(time.replies, 2);
    assert_eq!(time.total_ms, 32 * minute);
    assert_eq!(
        line(time),
        "owner: 2 replies · 32 min · median 16 min after a turn end (a wait counts 30 min at most)\n"
    );
    assert_eq!(line(OwnerTime::default()), "");
}
