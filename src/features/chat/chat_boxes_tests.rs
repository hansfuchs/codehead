use super::*;

#[test]
fn a_box_of_one_agent_splits_by_minute_with_a_timed_divider() {
    let mut thread = Thread::default();
    let at = |ts: u64, text: &str| Event {
        ts,
        agent: Some("ada".into()),
        kind: Kind::Text { text: text.into() },
    };
    let base = 1_795_090_200_000;

    thread.push(&at(base, "first"));
    thread.push(&at(base + 20_000, "same minute"));
    thread.push(&at(base + 65_000, "next minute"));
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

    assert_minute_divider(&thread, base, fold);
}

fn assert_minute_divider(thread: &Thread, base: u64, fold: Fold<'_>) {
    for look in [Look::Bubbles, Look::Lines] {
        let dump = text(&draw(thread, look, 60, &Colors::new(), &[], &fold, &Picker::default()));
        let rows: Vec<&str> = dump.lines().collect();
        let (m0, m1) = (clock(base), clock(base + 65_000));

        // 1 box (bubbles: 1 name row), its time the 1st item's; 1 divider: the 2nd minute
        if look == Look::Bubbles {
            assert_eq!(rows.iter().filter(|row| row.trim() == "ada").count(), 1, "{dump}");
            assert_eq!(rows[0].trim(), m0, "{dump}");
        }

        let div: Vec<usize> = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.contains("──"))
            .map(|(i, _)| i)
            .collect();

        assert_eq!(div.len(), 1, "{look:?}\n{dump}");

        let i = div[0];

        // bubbles: the divider spans the box, its time where the 1st row has it
        if look == Look::Bubbles {
            assert!(
                rows[i].starts_with("  ─") && rows[i].ends_with(&format!("─  {m1}")),
                "{dump}"
            );
        }

        assert!(rows[i].contains(&m1), "{look:?}\n{dump}");

        // blank rows above and below the divider
        let blank = |row: &str| {
            row.trim_matches(|character: char| character == '│' || character == ' ')
                .is_empty()
        };

        assert!(blank(rows[i - 1]) && blank(rows[i + 1]), "{look:?}\n{dump}");
        assert!(
            rows[..i].iter().any(|row| row.contains("same minute"))
                && rows[i..].iter().any(|row| row.contains("next minute")),
            "{look:?}\n{dump}"
        );
    }
}

#[test]
fn a_new_turn_shows_no_box_until_its_1st_output() {
    let mut thread = Thread::default();

    thread.push(&event_of(Some("ada"), Kind::TurnStart));
    thread.push(&event_of(
        Some("ada"),
        Kind::Text {
            text: "first answer".into(),
        },
    ));
    thread.push(&event_of(
        Some("ada"),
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
        },
    ));
    thread.push(&event_of(
        None,
        Kind::Prompt {
            from: "owner".into(),
            to: vec!["ada".into()],
            text: "next".into(),
        },
    ));
    thread.push(&event_of(Some("ada"), Kind::TurnStart));
    let fold = Fold {
        runs: &HashSet::new(),
        all_runs: false,
        thoughts: Thoughts::Hidden,
        open_thoughts: &HashSet::new(),
        all_thoughts: false,
        parts: &HashSet::new(),
        steps: &HashSet::new(),
    };
    let drawn = draw(
        &thread,
        Look::Bubbles,
        50,
        &Colors::new(),
        &[],
        &fold,
        &Picker::default(),
    );

    assert_wave_waits_for_output(thread, fold, &drawn);
}

fn assert_wave_waits_for_output(mut thread: Thread, fold: Fold<'_>, drawn: &Drawn) {
    let dump = text(drawn);
    let rows: Vec<&str> = dump.lines().collect();
    let bubble = rows.iter().position(|row| row.contains("next")).unwrap();

    // 0 output yet: 0 empty box below the owner's message, 0 wave on the answer above it
    assert!(drawn.waves.is_empty(), "{dump}");
    assert!(!rows[bubble..].contains(&"  ada"), "{dump}");
    assert_eq!(rows.iter().filter(|row| **row == "  ada").count(), 1, "{dump}");

    // the 1st output of the turn: the wave moves into its box (name row), 0 empty box
    thread.push(&event_of(Some("ada"), Kind::Text { text: "second".into() }));
    let after = draw(
        &thread,
        Look::Bubbles,
        50,
        &Colors::new(),
        &[],
        &fold,
        &Picker::default(),
    );
    let after_dump = text(&after);
    let rows: Vec<&str> = after_dump.lines().collect();

    assert_eq!(after.waves.len(), 1, "{after_dump}");
    assert!(
        rows[after.waves[0].row - 2].contains("second") && rows[after.waves[0].row] == "  ada",
        "{after_dump}"
    );
}

/// An agent's name: at the end of its box with 1 blank row below it (agent → agent too), cut to
/// fit; the open ask keeps its label on top; a box's name row is its last item's row.
#[test]
fn the_agent_name_sits_at_the_end_of_its_box() {
    let mut thread = Thread::default();

    thread.push(&event_of(Some("ada"), Kind::Text { text: "one".into() }));
    thread.push(&event_of(
        None,
        Kind::Prompt {
            from: "ada".into(),
            to: vec!["bob".into()],
            text: "take it".into(),
        },
    ));
    thread.push(&event_of(
        None,
        Kind::Prompt {
            from: "owner".into(),
            to: vec!["bob".into()],
            text: "go".into(),
        },
    ));
    thread.push(&event_of(Some("bob"), Kind::Ask { id: "q".into(), tool: "AskUserQuestion".into(), input: json!({"questions": [{"question": "color?", "header": "Color", "options": [{"label": "red", "description": ""}], "multiSelect": false}]}) }));
    let fold = Fold {
        runs: &HashSet::new(),
        all_runs: false,
        thoughts: Thoughts::Hidden,
        open_thoughts: &HashSet::new(),
        all_thoughts: false,
        parts: &HashSet::new(),
        steps: &HashSet::new(),
    };
    let drawn = draw(
        &thread,
        Look::Bubbles,
        40,
        &Colors::new(),
        &[],
        &fold,
        &Picker::default(),
    );
    let dump = text(&drawn);
    let rows: Vec<&str> = dump.lines().collect();

    let ada = rows.iter().position(|row| *row == "  ada").expect(&dump);

    assert!(
        rows[ada - 2] == "  one" && !rows[..ada].iter().any(|row| row.contains("ada")),
        "{dump}"
    );

    assert_box_padding(fold, &drawn, &dump, &rows, ada);
}

fn assert_box_padding(fold: Fold<'_>, drawn: &Drawn, dump: &str, rows: &[&str], ada: usize) {
    let in_box = |i: usize| {
        drawn.rows[i]
            .line
            .spans
            .last()
            .is_some_and(|span| span.style.bg.is_some())
    };

    let stamp = |row: &str| row.trim().len() == 5 && row.trim().contains(':');

    // padding: 0 blank row below a box's 1st row; its name row: 1 blank row above and below
    for (i, row) in rows.iter().enumerate() {
        if stamp(row) {
            assert!(!rows[i + 1].trim().is_empty(), "row {}: {dump}", i + 1);
        }

        if *row == "  ada" {
            assert!(in_box(i) && rows[i - 1].is_empty() && in_box(i - 1), "row {i}: {dump}");
            assert!(rows[i + 1].is_empty() && in_box(i + 1), "row {}: {dump}", i + 1);
            assert!(!in_box(i + 2), "row {}: {dump}", i + 2);
        }
    }

    // agent to agent: 1 row, 0 box
    let message = rows.iter().position(|row| row.contains("▸ ada")).expect(dump);

    assert!(rows[message].contains("take it") && !in_box(message), "{dump}");
    assert!(rows.iter().any(|row| row.starts_with("  bob asks")), "{dump}");
    assert!(rows.iter().all(|row| row.chars().count() <= 40), "{dump}");
    assert!(
        drawn.rows.iter().all(|row| crate::ui::padding::width(&row.line) <= 40),
        "{dump}"
    );

    // the name row: its box's last item's row
    assert!(drawn.starts[1] > ada, "{:?} {dump}", drawn.starts);

    // a name wider than the box: cut with …
    let mut long_name = Thread::default();

    long_name.push(&event_of(
        Some("a-very-long-agent-name"),
        Kind::Text { text: "hi".into() },
    ));
    let long_dump = text(&draw(
        &long_name,
        Look::Bubbles,
        14,
        &Colors::new(),
        &[],
        &fold,
        &Picker::default(),
    ));
    let last = long_dump.lines().rev().nth(1).unwrap();

    assert_eq!(last, "  a-very-lo…", "{long_dump}");
}
