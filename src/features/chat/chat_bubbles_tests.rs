use super::*;

#[test]
fn bubbles_box_turns_and_put_owner_messages_right() {
    let file = attached_file("bubble", "a.png");
    let mut thread = Thread::default();

    thread.push(&event_of(
        None,
        Kind::Prompt {
            from: "owner".into(),
            to: vec!["ada".into()],
            text: format!("fix it\n\nAttachments (read these files):\n- {}", file.display()),
        },
    ));
    thread.push(&event_of(Some("ada"), Kind::TurnStart));
    thread.push(&event_of(
        Some("ada"),
        Kind::Tool {
            id: "1".into(),
            name: "Bash".into(),
            input: json!({"command": "ls", "description": "List files"}),
        },
    ));
    thread.push(&event_of(
        Some("ada"),
        Kind::ToolResult {
            id: "1".into(),
            ok: true,
            output: "a".into(),
        },
    ));
    assert_owner_bubble(thread);
}

fn assert_owner_bubble(mut thread: Thread) {
    thread.push(&event_of(
        Some("ada"),
        Kind::Text {
            text: "※ SUMMARY\nDONE. it works.".into(),
        },
    ));
    let drawn = draw(
        &thread,
        Look::Bubbles,
        50,
        &Colors::new(),
        &[],
        &Fold {
            runs: &HashSet::new(),
            all_runs: false,
            thoughts: Thoughts::Hidden,
            open_thoughts: &HashSet::new(),
            all_thoughts: false,
            parts: &HashSet::new(),
            steps: &HashSet::new(),
        },
        &Picker::default(),
    );
    let dump = text(&drawn);
    let rows: Vec<&str> = dump.lines().collect();

    // the owner's bubble: right, the time in its 1st row, the file name below it
    let cells = drawn_rows(&drawn);
    let stamp = clock(1_000_000);
    let top = rows.iter().position(|row| row.trim() == stamp).unwrap();
    let body = rows.iter().position(|row| row.ends_with("  fix it")).unwrap();

    assert!(
        cells[top].starts_with(' ') && cells[top].ends_with(&format!("{stamp}  ")) && cells[top].width() == 50,
        "{dump}"
    );
    assert!(
        cells[body].width() == 50 && in_box(&drawn, body) && body == top + 1,
        "{dump}"
    );
    assert_agent_box(thread, &drawn, &dump, &rows);
}

fn assert_agent_box(mut thread: Thread, drawn: &Drawn, dump: &str, rows: &[&str]) {
    assert!(rows.iter().any(|row| row.ends_with("📎 a.png")), "{dump}");

    // the agent's turn: 1 box, its time in the 1st row, its name at its end with 1 blank row
    // below it (in view at the end of a box taller than the view), the run on 2 rows, the text
    let cells = drawn_rows(drawn);
    let bottom = rows.iter().position(|row| *row == "  ada").unwrap();

    assert_eq!(cells[bottom].width(), 50, "{dump}");
    assert_eq!(bottom, rows.len() - 2, "{dump}");
    assert!(rows[bottom + 1].is_empty() && in_box(drawn, bottom + 1), "{dump}");

    let top = rows.iter().rposition(|row| row.trim() == clock(1_000_000)).unwrap();

    assert!(
        cells[top].width() == 50 && (top..=bottom + 1).all(|i| in_box(drawn, i)),
        "{dump}"
    );

    let list = rows
        .iter()
        .position(|row| row.starts_with("  ▸ looked     List files"))
        .unwrap();

    assert!(cells[list].width() == 50, "{dump}");
    assert!(rows[list].ends_with(" 0s"), "{dump}");
    assert!(
        rows.iter().any(|row| row.starts_with("  ※ SUMMARY"))
            && rows.iter().any(|row| row.starts_with("  DONE. it works.")),
        "{dump}"
    );
    assert!(widest(drawn) <= 50);

    // at work: 1 wave in its name row, after the name
    assert_eq!(drawn.waves.len(), 1);
    assert_eq!(drawn.waves[0].col, 7, "{dump}");
    assert_eq!(drawn.waves[0].row, bottom);
    assert!(drawn.hits.values().any(|hit| *hit == Hit::Run(1)));

    // an answered question: the agent's question in its box, the answer as the owner's bubble
    thread.push(&event_of(Some("ada"), Kind::Ask { id: "q".into(), tool: "AskUserQuestion".into(), input: json!({"questions": [{"question": "color?", "header": "Color", "options": [{"label": "red", "description": ""}], "multiSelect": false}]}) }));
    assert_answered_question(thread);
}

fn assert_answered_question(mut thread: Thread) {
    thread.push(&event_of(
        Some("ada"),
        Kind::Answer {
            id: "q".into(),
            allow: true,
            label: "red".into(),
        },
    ));
    let dump = text(&draw(
        &thread,
        Look::Bubbles,
        50,
        &Colors::new(),
        &[],
        &Fold {
            runs: &HashSet::new(),
            all_runs: false,
            thoughts: Thoughts::Hidden,
            open_thoughts: &HashSet::new(),
            all_thoughts: false,
            parts: &HashSet::new(),
            steps: &HashSet::new(),
        },
        &Picker::default(),
    ));
    let rows: Vec<&str> = dump.lines().collect();
    let asked = rows.iter().position(|row| *row == "  ada asked").expect(&dump);

    assert!(
        rows[asked - 2] == "  color?" && rows[asked - 3].trim() == clock(1_000_000),
        "{dump}"
    );
    assert!(
        rows[asked + 1..]
            .iter()
            .any(|row| row.starts_with(' ') && row.trim_start() == "red"),
        "{dump}"
    );

    // declined: 0 answer bubble
    assert_declined_ask(thread);
}

fn assert_declined_ask(mut thread: Thread) {
    thread.push(&event_of(
        Some("ada"),
        Kind::Ask {
            id: "p".into(),
            tool: "Bash".into(),
            input: json!({"command": "rm x"}),
        },
    ));
    thread.push(&event_of(
        Some("ada"),
        Kind::Answer {
            id: "p".into(),
            allow: false,
            label: "deny".into(),
        },
    ));
    let dump = text(&draw(
        &thread,
        Look::Bubbles,
        50,
        &Colors::new(),
        &[],
        &Fold {
            runs: &HashSet::new(),
            all_runs: false,
            thoughts: Thoughts::Hidden,
            open_thoughts: &HashSet::new(),
            all_thoughts: false,
            parts: &HashSet::new(),
            steps: &HashSet::new(),
        },
        &Picker::default(),
    ));

    // ada still at work, 0 output since: 0 empty box below the declined ask
    let tail: Vec<&str> = dump.lines().rev().skip(1).take(8).collect();

    assert!(tail.iter().any(|row| row.starts_with("  denied")), "{dump}");
    assert_eq!(tail[0], "  ada asked to run", "{dump}");
}

#[test]
fn answers_to_several_questions_show_as_numbered_lists() {
    let mut thread = Thread::default();

    let question = |text: &str, header: &str, multi: bool| json!({"question": text, "header": header, "options": [{"label": "red", "description": ""}], "multiSelect": multi});

    thread.push(&event_of(
        Some("ada"),
        Kind::Ask {
            id: "q".into(),
            tool: "AskUserQuestion".into(),
            input: json!({"questions": [question("color?", "Color", false), question("sizes?", "Sizes", true)]}),
        },
    ));
    thread.push(&event_of(
        Some("ada"),
        Kind::Answer {
            id: "q".into(),
            allow: true,
            label: "1. **Color**: red\n2. **Sizes**\n   - small\n   - large".into(),
        },
    ));
    let dump = text(&draw(
        &thread,
        Look::Bubbles,
        50,
        &Colors::new(),
        &[],
        &Fold {
            runs: &HashSet::new(),
            all_runs: false,
            thoughts: Thoughts::Hidden,
            open_thoughts: &HashSet::new(),
            all_thoughts: false,
            parts: &HashSet::new(),
            steps: &HashSet::new(),
        },
        &Picker::default(),
    ));
    let rows: Vec<&str> = dump.lines().collect();

    assert!(rows.iter().any(|row| row.starts_with("  1. color?")), "{dump}");
    assert!(rows.iter().any(|row| row.starts_with("  2. sizes?")), "{dump}");
    assert!(rows.iter().any(|row| row.contains("1. Color: red")), "{dump}");
    assert!(
        rows.iter()
            .any(|row| row.contains("2. Sizes") && !row.contains("small")),
        "{dump}"
    );
    assert!(rows.iter().any(|row| row.contains("• small")), "{dump}");
    assert!(rows.iter().any(|row| row.contains("• large")), "{dump}");
}

#[test]
fn agent_boxes_stop_at_120_columns_owner_bubbles_stay_right() {
    let mut thread = Thread::default();

    thread.push(&event_of(
        None,
        Kind::Prompt {
            from: "owner".into(),
            to: vec!["ada".into()],
            text: "go".into(),
        },
    ));
    thread.push(&event_of(Some("ada"), Kind::TurnStart));
    thread.push(&event_of(
        Some("ada"),
        Kind::Text {
            text: "word ".repeat(80),
        },
    ));
    let drawn = draw(
        &thread,
        Look::Bubbles,
        200,
        &Colors::new(),
        &[],
        &Fold {
            runs: &HashSet::new(),
            all_runs: false,
            thoughts: Thoughts::Hidden,
            open_thoughts: &HashSet::new(),
            all_thoughts: false,
            parts: &HashSet::new(),
            steps: &HashSet::new(),
        },
        &Picker::default(),
    );
    let dump = text(&drawn);
    let cells = drawn_rows(&drawn);

    let owner = cells.iter().find(|row| row.trim_end().ends_with("  go")).unwrap();
    let agent: Vec<&str> = dump.lines().filter(|row| row.contains("word")).collect();

    assert!(owner.width() == 200, "{dump}");
    assert!(
        !agent.is_empty() && agent.iter().all(|row| row.trim_end().width() <= 120),
        "{dump}"
    );
}
