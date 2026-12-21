use super::*;

#[test]
fn owner_messages_have_0_copy_button_in_both_looks() {
    let mut thread = Thread::default();
    let msg = "fix **the deploy**\nsecond line";

    thread.push(&event_of(
        None,
        Kind::Prompt {
            from: "owner".into(),
            to: vec!["ada".into()],
            text: msg.into(),
        },
    ));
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

    for look in [Look::Bubbles, Look::Lines] {
        let drawn = draw(&thread, look, 70, &Colors::new(), &[], &fold, &Picker::default());
        let dump = text(&drawn);

        assert!(drawn.rows.iter().all(|row| row.copies.is_empty()), "{look:?}: {dump}");
        assert!(!dump.contains("copy"), "{look:?}: {dump}");
    }
}

#[test]
fn owner_messages_render_markdown_in_both_looks() {
    let mut thread = Thread::default();

    thread.push(&event_of(
        None,
        Kind::Prompt {
            from: "owner".into(),
            to: vec!["ada".into()],
            text: "fix **the deploy** now\n- 1st `step`\n- 2nd step\nkeep this line".into(),
        },
    ));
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

    for look in [Look::Bubbles, Look::Lines] {
        let drawn = draw(&thread, look, 70, &Colors::new(), &[], &fold, &Picker::default());
        let dump = text(&drawn);

        assert!(
            dump.contains("fix the deploy now") && !dump.contains("**"),
            "{look:?} bold: 0 asterisks\n{dump}"
        );
        assert!(
            dump.contains("• 1st step") && dump.contains("• 2nd step") && !dump.contains('`'),
            "{look:?} list + inline code\n{dump}"
        );

        // a line break of the source stays
        assert!(
            dump.lines()
                .any(|line| line.trim_end().trim_end_matches('│').trim().ends_with("keep this line")),
            "{look:?}\n{dump}"
        );

        let bold = drawn
            .rows
            .iter()
            .flat_map(|row| row.line.spans.iter())
            .find(|span| span.content.contains("deploy"))
            .unwrap();

        assert!(bold.style.add_modifier.contains(Modifier::BOLD), "{look:?} bold span");
    }
}
