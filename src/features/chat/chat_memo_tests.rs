use super::*;

#[test]
fn memo_redraw_shows_new_tool_output_and_equals_a_cold_draw() {
    let mut thread = Thread::default();

    thread.push(&event_of(
        Some("ada"),
        Kind::Tool {
            id: "1".into(),
            name: "Bash".into(),
            input: json!({"command": "ls"}),
        },
    ));
    let open: HashSet<usize> = [1].into();
    let none = HashSet::new();
    let fold = Fold {
        runs: &open,
        all_runs: false,
        thoughts: Thoughts::Hidden,
        open_thoughts: &none,
        all_thoughts: false,
        parts: &HashSet::new(),
        steps: &HashSet::new(),
    };
    let first = text(&draw(
        &thread,
        Look::Bubbles,
        60,
        &Colors::new(),
        &[],
        &fold,
        &Picker::default(),
    ));

    assert!(!first.contains("fresh-output"), "{first}");

    thread.push(&event_of(
        Some("ada"),
        Kind::ToolResult {
            id: "1".into(),
            ok: true,
            output: "fresh-output".into(),
        },
    ));
    verify_memo_redraw_shows_new_tool_output_and_equals_a_cold_draw(thread, fold);
}

fn verify_memo_redraw_shows_new_tool_output_and_equals_a_cold_draw(mut thread: Thread, fold: Fold<'_>) {
    thread.push(&event_of(Some("ada"), Kind::Text { text: "a **b**".into() }));
    let warm = text(&draw(
        &thread,
        Look::Bubbles,
        60,
        &Colors::new(),
        &[],
        &fold,
        &Picker::default(),
    ));

    assert!(warm.contains("fresh-output"), "{warm}");

    let again = text(&draw(
        &thread,
        Look::Bubbles,
        60,
        &Colors::new(),
        &[],
        &fold,
        &Picker::default(),
    ));

    assert_eq!(warm, again);

    // a new width: new rows, 0 stale ones
    let narrow = draw(
        &thread,
        Look::Bubbles,
        30,
        &Colors::new(),
        &[],
        &fold,
        &Picker::default(),
    );

    assert!(widest(&narrow) <= 30);
}

#[test]
fn warmed_bodies_equal_bodies_laid_out_in_place() {
    let bar = vec![Span::styled("│ ", Style::default().fg(Color::Cyan))];
    let texts: Vec<String> = (0..100)
        .map(|i| format!("**message {i}**: see `src/f{i}.rs`\n\n- a\n- b"))
        .collect();
    let jobs = texts.iter().map(|text| (text.as_str(), 40, bar.clone())).collect();

    crate::features::chat::memo::warm_markdown(jobs);

    for text in &texts {
        let made = crate::ui::markdown::markdown(text, 40, &bar);
        let kept = crate::features::chat::memo::markdown(text, 40, &bar);

        assert_eq!(rows_text(&kept), rows_text(&made));
    }

    assert_eq!(crate::features::chat::memo::entries(), 100);
}

#[test]
fn a_full_draw_warms_exactly_the_bodies_it_draws() {
    let mut thread = Thread::default();

    for i in 0..80 {
        thread.push(&event_of(
            None,
            Kind::Prompt {
                from: "owner".into(),
                to: vec!["ada".into(), "bob".into()],
                text: format!("turn {i}: ask @ada"),
            },
        ));
        thread.push(&event_of(
            Some("ada"),
            Kind::Text {
                text: format!("answer {i} to @bob"),
            },
        ));
    }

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
    let colors = Colors::from([("ada".to_string(), Color::Cyan), ("bob".to_string(), Color::Red)]);

    for look in [Look::Bubbles, Look::Lines] {
        crate::features::chat::memo::sweep();
        crate::features::chat::memo::sweep();
        let warmed = text(&draw(&thread, look, 90, &colors, &[], &fold, &Picker::default()));
        let entries = crate::features::chat::memo::entries();

        crate::features::chat::memo::sweep();
        crate::features::chat::memo::sweep();
        crate::ui::markdown::set_marks(Vec::new());
        let again = text(&draw(&thread, look, 90, &colors, &[], &fold, &Picker::default()));

        // 80 prompts, 80 answers: a warmed body under a key the draw never asks for would be 1
        // entry more per message
        assert_eq!(warmed, again, "{look:?}");
        assert_eq!(entries, 160, "{look:?}");
    }
}

fn rows_text(rows: &[Row]) -> Vec<String> {
    rows.iter().map(|row| format!("{:?}", row.line)).collect()
}
