use super::*;

/// TURNS turns: an owner prompt, then an agent message with code.
fn turns(turns: usize) -> Thread {
    let mut thread = Thread::default();

    for turn in 0..turns {
        for (agent, kind) in [
            (
                None,
                Kind::Prompt {
                    from: "owner".into(),
                    to: vec!["ada".into()],
                    text: format!("task {turn}"),
                },
            ),
            (
                Some("ada"),
                Kind::Text {
                    text: format!("done {turn}:\n\n```rust\nfn f() -> u32 {{ {turn} }}\n```"),
                },
            ),
        ] {
            thread.push(&Event {
                ts: 1_000_000 + turn as u64 * 60_000,
                agent: agent.map(String::from),
                kind,
            });
        }
    }

    thread
}

fn rows_of(drawn: &Drawn) -> Vec<String> {
    drawn.rows.iter().map(|row| format!("{:?}", row.line)).collect()
}

fn live(thread: &mut Thread, text: &str) {
    thread.items.push(Item::Text {
        agent: "ada".into(),
        text: text.into(),
        ts: 0,
        thoughts: Vec::new(),
        key: 0,
    });
}

/// A streamed chunk on kept rows (`prefix`) draws exactly what a full draw draws, in both looks;
/// a logged event draws all again.
#[test]
fn kept_rows_of_earlier_turns_draw_the_same_as_a_full_draw() {
    let mut thread = turns(30);

    let none = HashSet::new();
    let fold = Fold {
        runs: &none,
        all_runs: false,
        thoughts: Thoughts::Hidden,
        open_thoughts: &none,
        all_thoughts: false,
        parts: &HashSet::new(),
        steps: &HashSet::new(),
    };
    let colors = Colors::from([("ada".to_string(), Color::Cyan)]);

    let draw_on = |thread: &Thread, look: Look, previous: Drawn| {
        draw_reusing(thread, (look, 100), &colors, &[], &fold, &Picker::default(), previous)
    };

    for look in [Look::Bubbles, Look::Lines] {
        live(&mut thread, "first chunk");
        let first = draw_on(&thread, look, Drawn::default());

        thread.items.pop();
        live(&mut thread, "first chunk and a **second** one");

        let kept = first.resume.is_some();
        let reused = draw_on(&thread, look, first);
        let full = draw_on(&thread, look, Drawn::default());

        assert!(kept, "{look:?}: 0 checkpoint");
        assert_eq!(rows_of(&reused), rows_of(&full), "{look:?}");
        assert_eq!(reused.starts, full.starts, "{look:?}");

        thread.items.pop();
    }
}

/// A new logged message in the current turn keeps the earlier turns' rows; a turn change of
/// state (an agent at work) draws all again. Both: the same rows as a full draw.
#[test]
fn a_logged_event_keeps_earlier_turns_and_draws_the_same() {
    let mut thread = turns(30);

    let none = HashSet::new();
    let fold = Fold {
        runs: &none,
        all_runs: false,
        thoughts: Thoughts::Hidden,
        open_thoughts: &none,
        all_thoughts: false,
        parts: &HashSet::new(),
        steps: &HashSet::new(),
    };
    let colors = Colors::from([("ada".to_string(), Color::Cyan)]);

    let draw_on = |thread: &Thread, previous: Drawn| {
        draw_reusing(
            thread,
            (Look::Bubbles, 100),
            &colors,
            &[],
            &fold,
            &Picker::default(),
            previous,
        )
    };

    let event = |text: &str| Event {
        ts: 2_000_000,
        agent: Some("ada".into()),
        kind: Kind::Text { text: text.into() },
    };

    let first = draw_on(&thread, Drawn::default());

    thread.push(&event("a new message in the turn"));

    let touched = thread.touched.get();
    let reused = draw_on(&thread, first);
    let full = draw_on(&thread, Drawn::default());

    assert_eq!(touched, usize::MAX, "an append changes 0 earlier item");
    assert_eq!(rows_of(&reused), rows_of(&full));
}

/// A new turn (an owner prompt) goes on from the last turn's kept rows: the same as a full draw.
#[test]
fn a_new_turn_goes_on_from_the_kept_rows() {
    let mut thread = turns(20);
    let none = HashSet::new();
    let fold = Fold {
        runs: &none,
        all_runs: false,
        thoughts: Thoughts::Hidden,
        open_thoughts: &none,
        all_thoughts: false,
        parts: &HashSet::new(),
        steps: &HashSet::new(),
    };
    let colors = Colors::from([("ada".to_string(), Color::Cyan)]);

    let draw_on = |thread: &Thread, previous: Drawn| {
        draw_reusing(
            thread,
            (Look::Lines, 100),
            &colors,
            &[],
            &fold,
            &Picker::default(),
            previous,
        )
    };

    let first = draw_on(&thread, Drawn::default());

    thread.push(&Event {
        ts: 9_000_000,
        agent: None,
        kind: Kind::Prompt {
            from: "owner".into(),
            to: vec!["ada".into()],
            text: "task 20".into(),
        },
    });

    let reused = draw_on(&thread, first);
    let full = draw_on(&thread, Drawn::default());

    assert_eq!(rows_of(&reused), rows_of(&full));
}
