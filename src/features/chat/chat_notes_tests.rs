use super::*;

fn thread_of(events: &[Event]) -> Thread {
    let mut thread = Thread::default();

    for event in events {
        thread.push(event);
    }

    thread
}

/// THREAD drawn in LOOK at WIDTH on top of PREVIOUS, as a redraw after a resize does.
fn redrawn(thread: &Thread, (look, width): (Look, u16), previous: Drawn) -> Drawn {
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

    draw_reusing(
        thread,
        (look, width),
        &Colors::new(),
        &[],
        &fold,
        &Picker::default(),
        previous,
    )
}

fn drawn_in(look: Look, events: &[Event]) -> Drawn {
    redrawn(&thread_of(events), (look, 60), Drawn::default())
}

fn error(message: &str) -> Event {
    event_of(
        Some("ada"),
        Kind::Error {
            message: message.into(),
        },
    )
}

fn rows_of(drawn: &Drawn) -> Vec<String> {
    text(drawn)
        .lines()
        .filter(|row| !row.trim().is_empty())
        .map(str::to_string)
        .collect()
}

fn turn_end() -> Kind {
    Kind::TurnEnd {
        cost: 0.0,
        input: 0,
        output: 0,
        cache_read: 0,
        cache_write: 0,
        ctx: 0,
        window: 0,
        ms: 1,
        error: None,
    }
}

fn guard_event() -> Event {
    event_of(
        Some("ada"),
        Kind::Guard {
            refs: vec![crate::engine::store::MovedRef {
                name: "refs/heads/main".into(),
                before: "0e116496c8e5606ffc0dbd19410677f8827f6c92".into(),
                after: Some("15d5d2a0000000000000000000000000000000000".into()),
                whose: "default branch".into(),
            }],
            later: vec![".envrc".into()],
        },
    )
}

fn status(state: &str, text: &str) -> Event {
    event_of(
        Some("ada"),
        Kind::Status {
            state: state.into(),
            note: text.into(),
        },
    )
}

fn says(text: &str) -> Event {
    event_of(Some("ada"), Kind::Text { text: text.into() })
}

/// An error is the owner's turn: a band as wide as the chat, what to press under what broke.
#[test]
fn an_error_is_a_band_over_the_whole_width() {
    for look in [Look::Lines, Look::Bubbles] {
        let drawn = drawn_in(look, &[error("session ended")]);
        let rows = rows_of(&drawn);

        assert_eq!(rows[0].trim_end(), " ada stopped:  session ended", "{rows:#?}");
        assert_eq!(rows[1].trim_end(), " enter: send again", "{rows:#?}");
        assert!(drawn.rows[..2].iter().all(|row| row.line.width() == 60), "{rows:#?}");
    }
}

#[test]
fn a_band_wraps_again_after_a_resize() {
    let thread = thread_of(&[error("the session ended early")]);

    for look in [Look::Lines, Look::Bubbles] {
        let wide = redrawn(&thread, (look, 60), Drawn::default());
        let narrow = rows_of(&redrawn(&thread, (look, 20), wide));

        assert!(narrow.len() > 2, "{narrow:#?}");
        assert!(narrow.iter().all(|row| row.width() <= 20), "{narrow:#?}");
    }
}

/// `waits for you` stands under the agent's last message, also when it said so before it.
#[test]
fn the_band_stands_under_the_last_message_of_the_turn() {
    let turn = [
        event_of(Some("ada"), Kind::TurnStart),
        status("review", "please read the plan"),
        says("here is the plan"),
        event_of(Some("ada"), turn_end()),
    ];
    let rows = rows_of(&drawn_in(Look::Lines, &turn));
    let last = rows.last().unwrap();

    assert!(last.contains("ada waits for you  please read the plan"), "{rows:#?}");
}

#[test]
fn an_answered_band_goes() {
    let mut thread = thread_of(&[status("review", "please read the plan")]);

    thread.push(&event_of(Some("ada"), Kind::TurnStart));
    let rows = rows_of(&redrawn(&thread, (Look::Lines, 60), Drawn::default()));

    assert!(!rows.iter().any(|row| row.contains("waits for you")), "{rows:#?}");
}

#[test]
fn agents_that_join_at_once_share_a_line() {
    let mut thread = Thread::default();

    for agent in ["ada", "bob", "eve"] {
        thread.note_crowd(agent.into(), "joined");
    }

    let rows = rows_of(&redrawn(&thread, (Look::Lines, 60), Drawn::default()));

    assert_eq!(rows.len(), 1, "{rows:#?}");
    assert!(rows[0].starts_with("──────── ada, bob and eve joined ──"), "{rows:#?}");
}

#[test]
fn an_empty_enter_sends_the_message_again_only_if_nothing_was_done_since() {
    let prompt = event_of(
        None,
        Kind::Prompt {
            from: "owner".into(),
            to: vec!["ada".into()],
            text: "go".into(),
        },
    );
    let mut thread = thread_of(&[prompt, error("Broken pipe (os error 32)")]);

    assert_eq!(thread.retry_agent(), Some("ada"));
    assert_eq!(thread.unanswered("ada"), Some("go"));

    thread.push(&says("half of it"));

    assert_eq!(thread.unanswered("ada"), None);
}

/// A guard note: a hairline, its headline, the moved ref with short ids and whose work it is,
/// the put-back command behind a copy button; 0 error hint (the turn ended fine).
#[test]
fn a_guard_note_lists_each_ref_with_a_copy_button() {
    for look in [Look::Lines, Look::Bubbles] {
        let drawn = drawn_in(look, &[guard_event()]);
        let dump = text(&drawn);
        let undo = "git update-ref refs/heads/main 0e116496c8e5606ffc0dbd19410677f8827f6c92";
        let copy = drawn
            .rows
            .iter()
            .flat_map(|row| row.copies.iter())
            .find(|copy| copy.2 == undo);

        assert!(
            dump.contains("ada touched what is not its own") && dump.contains("\n    moved 1 branch of other work"),
            "{dump}"
        );
        assert!(
            dump.contains("\n    main  0e11649 → 15d5d2a · default branch"),
            "{dump}"
        );
        assert!(
            dump.contains("\n     copy  git update-ref refs/heads/main\n           0e11649"),
            "{dump}"
        );
        assert_eq!(copy.map(|copy| (copy.0, copy.1)), Some((4, 10)), "{dump}");
        assert!(dump.contains("\n    changed 1 thing that runs as you later"), "{dump}");
        assert!(dump.contains("\n    .envrc"), "{dump}");
        assert_eq!(dump.matches("ada").count(), 1, "{dump}");
        assert!(!dump.contains("Send a message"), "{dump}");
    }
}

/// A narrower chat lays the put-back command out again: the copy button stays on its 1st row.
#[test]
fn a_guard_note_wraps_again_after_a_resize() {
    let thread = thread_of(&[guard_event()]);

    for look in [Look::Lines, Look::Bubbles] {
        let wide = redrawn(&thread, (look, 60), Drawn::default());
        let narrow = redrawn(&thread, (look, 30), wide);
        let dump = text(&narrow);
        let copy = narrow.rows.iter().position(|row| !row.copies.is_empty()).unwrap();

        assert!(narrow.rows.iter().all(|row| row.line.width() <= 30), "{dump}");
        assert!(dump.contains("\n     copy  git"), "{dump}");
        assert!(
            narrow.rows[copy].line.to_string().starts_with("     copy  git"),
            "{dump}"
        );
    }
}
