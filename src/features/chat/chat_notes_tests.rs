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

/// A note of 1 row stays 1 row: `● ada text`.
#[test]
fn a_short_note_stays_on_its_agent_row() {
    for look in [Look::Lines, Look::Bubbles] {
        let rows = rows_of(&drawn_in(look, &[error("session ended")]));

        assert_eq!(rows[0], "● ada session ended", "{rows:#?}");
        assert_eq!(rows[1], "  Send a message to continue.", "{rows:#?}");
    }
}

/// A long note with 2 lines: `● ada` has its own row, every row of the text starts under the
/// agent's name.
#[test]
fn a_long_note_starts_under_its_agent_row() {
    let message = format!(
        "{}\nsecond line",
        "refs of other work moved during this turn ".repeat(3)
    );

    for look in [Look::Lines, Look::Bubbles] {
        let rows = rows_of(&drawn_in(look, &[error(&message)]));
        let second = rows.iter().position(|row| row.contains("second line")).unwrap();

        assert_eq!(rows[0], "● ada", "{rows:#?}");
        assert!(second > 2, "the message wraps: {rows:#?}");
        assert!(
            rows[1..=second]
                .iter()
                .all(|row| row.starts_with("  ") && !row[2..].starts_with(' ')),
            "{rows:#?}"
        );
        assert_eq!(rows.join("\n").matches("ada").count(), 1, "{rows:#?}");
    }
}

/// A narrower chat draws the note again in its width: 1 row at 60 columns, `● ada` alone at 20.
#[test]
fn a_note_wraps_again_after_a_resize() {
    let thread = thread_of(&[error("the session ended early")]);

    for look in [Look::Lines, Look::Bubbles] {
        let wide = redrawn(&thread, (look, 60), Drawn::default());
        let wide_rows = rows_of(&wide);
        let narrow = rows_of(&redrawn(&thread, (look, 20), wide));

        assert_eq!(wide_rows[0], "● ada the session ended early", "{wide_rows:#?}");
        assert_eq!(narrow[..3], ["● ada", "  the session ended", "  early"], "{narrow:#?}");
    }
}

/// A guard note: `● ada` alone, its headline, the moved ref with short ids and whose work it is,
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

        assert!(dump.contains("● ada\n  moved 1 branch of other work"), "{dump}");
        assert!(dump.contains("\n  main  0e11649 → 15d5d2a · default branch"), "{dump}");
        assert!(
            dump.contains("\n   copy  git update-ref refs/heads/main\n         0e11649"),
            "{dump}"
        );
        assert_eq!(copy.map(|copy| (copy.0, copy.1)), Some((2, 8)), "{dump}");
        assert!(dump.contains("\n  changed 1 thing that runs as you later"), "{dump}");
        assert!(dump.contains("\n  .envrc"), "{dump}");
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
        assert!(
            dump.contains("\n   copy  git update-ref\n         refs/heads/main"),
            "{dump}"
        );
        assert!(narrow.rows[copy].line.to_string().starts_with("   copy  git"), "{dump}");
    }
}
