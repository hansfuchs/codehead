use super::*;

pub(super) fn key_event(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

pub(super) fn typed(tab: &mut SequencesTab, text: &str) {
    for character in text.chars() {
        tab.key(key_event(KeyCode::Char(character)));
    }
}

/// `my review` names the file of the step `my-review`: the picker takes that step, its text stays.
#[test]
fn a_name_an_existing_step_has_takes_that_step() {
    crate::engine::sequences::fixtures::install();

    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let steps = sequences::user_dir("steps");

    std::fs::create_dir_all(&steps).unwrap();
    std::fs::write(steps.join("my-review.md"), "Read it twice.\n").unwrap();

    let mut tab = SequencesTab::new(None);

    tab.key(key_event(KeyCode::Char('n')));
    typed(&mut tab, "taken name");
    tab.key(key_event(KeyCode::Enter));
    typed(&mut tab, "my review");
    tab.key(key_event(KeyCode::Down));
    tab.key(key_event(KeyCode::Enter));

    let kept = std::fs::read_to_string(steps.join("my-review.md")).unwrap();
    let lib = Library::load(None);
    let nodes = sequences::resolve(lib.sequence("taken-name").unwrap(), &lib);

    std::fs::remove_file(steps.join("my-review.md")).unwrap();
    std::fs::remove_dir_all(sequences::user_dir(sequences::SEQUENCES)).unwrap();

    assert_eq!(kept, "Read it twice.\n");
    assert_eq!(nodes[0].text.trim(), "Read it twice.");
}

#[test]
fn a_new_sequence_gets_steps_a_loop_and_a_promoted_one_off() {
    crate::engine::sequences::fixtures::install();

    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _ = std::fs::remove_dir_all(sequences::user_dir("flows").parent().unwrap());
    let mut tab = SequencesTab::new(None);

    // n: name → the rail with the step picker open
    tab.key(key_event(KeyCode::Char('n')));
    typed(&mut tab, "my flow");
    tab.key(key_event(KeyCode::Enter));

    assert!(tab.picker.is_some() && tab.focus == Focus::Rail);

    typed(&mut tab, "plan");
    tab.key(key_event(KeyCode::Enter));

    // the 2nd step: a one-off, its editor opens
    tab.key(key_event(KeyCode::Char('a')));
    typed(&mut tab, "check the docs");
    tab.key(key_event(KeyCode::Enter));

    assert!(matches!(
        tab.editor.as_ref().map(|editor| &editor.what),
        Some(Edit::Node(1, None))
    ));

    tab.key(key_event(KeyCode::Esc));

    // L on the one-off: back to step 1, until text
    tab.key(key_event(KeyCode::Char('L')));
    tab.key(key_event(KeyCode::Up));
    tab.key(key_event(KeyCode::Enter));
    typed(&mut tab, "docs match");
    tab.key(key_event(KeyCode::Enter));
    let lib = Library::load(None);
    let sequence = lib.sequence("my-flow").unwrap();

    assert_eq!(sequence.layer, Layer::User);

    let resolved = sequences::resolve(sequence, &lib);

    assert_eq!(resolved.len(), 2);
    assert_eq!(
        resolved[1]
            .loops
            .as_ref()
            .map(|loops| (loops.0, loops.1.as_str(), loops.2)),
        Some((0, "docs match", 3))
    );

    // s: the one-off becomes a shared step
    tab.key(key_event(KeyCode::Char('s')));
    tab.key(key_event(KeyCode::Enter));
    let lib = Library::load(None);

    assert_eq!(
        lib.sequence("my-flow").unwrap().steps[1].uses.as_deref(),
        Some("check-the-docs")
    );
    assert_eq!(lib.step("check-the-docs").unwrap().text, "check the docs");

    let _ = std::fs::remove_dir_all(sequences::user_dir("flows").parent().unwrap());
}

#[test]
fn editing_a_shared_step_from_a_sequence_changes_it_for_every_sequence() {
    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _ = std::fs::remove_dir_all(sequences::user_dir("flows").parent().unwrap());

    crate::engine::sequences::fixtures::install();
    let mut tab = SequencesTab::new(None);

    tab.open("chore");

    // enter on step 1 (implement): the text field has the focus
    tab.key(key_event(KeyCode::Enter));

    assert!(matches!(
        tab.editor.as_ref().map(|editor| &editor.what),
        Some(Edit::Node(0, Some(_)))
    ));

    typed(&mut tab, " ZZ");

    // esc: 0 save, the editor stays (edits); ctrl+s saves
    tab.key(key_event(KeyCode::Esc));

    assert!(tab.editor.is_some() && !Library::load(None).step("implement").unwrap().text.ends_with(" ZZ"));

    tab.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    let lib = Library::load(None);

    assert!(lib.step("implement").unwrap().text.ends_with(" ZZ"));
    assert!(lib.step("implement").unwrap().edited);

    // the other sequences see it too
    let new_feature = lib.sequence("new-feature").unwrap();

    assert!(
        sequences::resolve(new_feature, &lib)
            .iter()
            .any(|node| node.text.ends_with(" ZZ"))
    );

    let _ = std::fs::remove_dir_all(sequences::user_dir("flows").parent().unwrap());
}

#[test]
fn a_click_on_the_filter_row_types_in_it_and_one_below_ends_it() {
    crate::engine::sequences::fixtures::install();

    let mut tab = SequencesTab::new(None);
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();

    terminal.draw(|frame| tab.draw(frame, frame.area(), true)).unwrap();

    let click = |at: Rect| MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: at.x + 1,
        row: at.y,
        modifiers: KeyModifiers::NONE,
    };

    tab.mouse(click(tab.hit_regions.filter));
    typed(&mut tab, "pl");

    tab.paste("an");

    assert!(tab.filtering && tab.filter == "plan");

    tab.mouse(click(tab.hit_regions.list_rect));

    assert!(!tab.filtering && tab.filter == "plan");
}

#[test]
fn agent_keys_on_an_if_step_say_what_edits_it_and_write_0_file() {
    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut tab = SequencesTab::new(None);
    let thorough = tab.lib.sequence("thorough").cloned().unwrap();
    let reviewed = thorough.steps.len() - 1;

    tab.sequence = Some(thorough.clone());
    tab.focus = Focus::Rail;
    tab.node = reviewed;

    for code in [KeyCode::Char('g'), KeyCode::Char('L'), KeyCode::Char('o')] {
        tab.key(key_event(code));
    }

    tab.key(key_event(KeyCode::Char('s')));

    assert_eq!(tab.sequence.as_ref(), Some(&thorough));
    assert_eq!(Library::load(None).sequence("thorough").unwrap().layer, Layer::Builtin);
    assert!(tab.editor.is_none() && tab.ask.is_none() && tab.target.is_none());
    assert_eq!(
        tab.error.as_deref(),
        Some("an if step: enter edits its fields (this key shapes agent steps)")
    );
}

#[test]
fn the_builder_shows_a_guest_and_a_move_keeps_it() {
    crate::engine::sequences::fixtures::install();

    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = sequences::user_dir("sequences");

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("guest-review.toml"),
        "name = \"guest review\"\n[[step]]\ntext = \"build it\"\n[[step]]\ntext = \"review it\"\nagent = \"DNA\"\n",
    )
    .unwrap();

    let mut tab = SequencesTab::new(None);
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();

    tab.sequence = tab.lib.sequence("guest-review").cloned();
    tab.focus = Focus::Rail;
    tab.node = 1;
    terminal.draw(|frame| tab.draw(frame, frame.area(), true)).unwrap();

    let drawn: String = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect();

    assert!(drawn.contains("review it") && drawn.contains("@DNA"), "{drawn}");

    tab.key(key_event(KeyCode::Char('K')));

    let saved = Library::load(None).sequence("guest-review").cloned().unwrap();

    assert_eq!(saved.steps[0].agent.as_deref(), Some("DNA"));

    let _ = std::fs::remove_file(dir.join("guest-review.toml"));
}

#[test]
fn a_budget_shows_in_the_head_before_it_trips() {
    let mut sequence = crate::engine::sequences::Sequence {
        name: "ship".into(),
        budget_minutes: Some(90),
        ..Default::default()
    };

    let budgeted = budget_label(&sequence);

    sequence.budget_minutes = None;
    let unlimited = budget_label(&sequence);

    assert_eq!((budgeted.as_str(), unlimited.as_str()), (" · 90 min", ""));
}
