use super::*;

#[test]
fn cmd_or_ctrl_enter_starts() {
    for message in [KeyModifiers::CONTROL, KeyModifiers::SUPER] {
        let mut app = test_app();

        app.compose.title.set_text("Fix deploy");

        // ctrl+s saves a draft (the form starts over), never starts
        key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);

        assert!(app.outcome.is_none(), "ctrl+s must not start");

        app.compose.title.set_text("Fix deploy");
        key(&mut app, KeyCode::Enter, message);

        assert!(matches!(app.outcome, Some(Outcome::New { .. })));
    }
}

#[test]
fn double_esc_quits() {
    let mut app = test_app();

    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);

    assert!(app.outcome.is_none());

    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);

    assert!(matches!(app.outcome, Some(Outcome::Quit)));

    // another key between the 2 esc: no quit
    let mut fresh = test_app();

    key(&mut fresh, KeyCode::Esc, KeyModifiers::NONE);
    key(&mut fresh, KeyCode::Down, KeyModifiers::NONE);
    key(&mut fresh, KeyCode::Esc, KeyModifiers::NONE);

    assert!(fresh.outcome.is_none());
}

#[test]
fn escape_never_switches_main_tabs() {
    for tab in [Tab::New, Tab::Threads, Tab::Agents, Tab::Settings] {
        let mut app = test_app();

        app.switch_tab(tab);
        key(&mut app, KeyCode::Esc, KeyModifiers::NONE);

        assert!(app.cur_tab() == tab && app.outcome.is_none());

        key(&mut app, KeyCode::Esc, KeyModifiers::NONE);

        assert_eq!(app.cur_tab(), tab);
        assert!(
            matches!(app.outcome, Some(Outcome::Quit)),
            "esc esc in {tab:?}: codehead closes"
        );
    }
}

#[test]
fn escape_closes_local_controls_without_switching_tabs() {
    let mut app = test_app();

    app.switch_tab(Tab::Agents);
    app.run(Act::NewAgent);
    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);

    assert!(app.overlays.modal.is_none() && app.tab == Tab::Agents);

    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);

    assert!(app.outcome.is_none() && app.tab == Tab::Agents);

    app.switch_tab(Tab::Threads);
    key(&mut app, KeyCode::Char('f'), KeyModifiers::CONTROL);
    app.paste("thread filter");
    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);

    assert!(!app.thread_list.tlist.filtering && app.tab == Tab::Threads);

    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);

    assert!(app.outcome.is_none() && app.tab == Tab::Threads);

    app.open_notes();
    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);

    assert!(app.outcome.is_none() && app.compose.screen == Screen::Compose);

    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);

    assert!(matches!(app.outcome, Some(Outcome::Quit)));
}

#[test]
fn prompt_at_agents_and_attachments() {
    let mut app = test_app();

    app.agent_list.agents = vec![
        Agent {
            name: "amon".into(),
            ..Default::default()
        },
        Agent {
            name: "nova".into(),
            ..Default::default()
        },
    ];
    app.compose.title.set_text("t");
    app.compose.field = Field::Prompt;

    for character in "ask @n".chars() {
        key(&mut app, KeyCode::Char(character), KeyModifiers::NONE);
    }

    println!("--- @ dropdown\n{}", dump(&mut app, 80, 24));
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);

    assert_eq!(app.compose.prompt.text(), "ask @nova ");

    // esc closes the dropdown, 0 tab switch
    key(&mut app, KeyCode::Char('@'), KeyModifiers::NONE);
    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);

    assert!(app.compose.screen == Screen::Compose && app.compose.prompt.text() == "ask @nova @");

    // a dropped image path → marker + attachment list
    let img = std::env::temp_dir().join(format!("codehead-att-{}.png", std::process::id()));

    std::fs::write(&img, b"\x89PNG").unwrap();
    app.paste(&img.display().to_string());

    assert!(app.compose.prompt.text().ends_with("[Image #1]"));

    let message = app.message();

    assert!(
        message.ends_with(&format!(
            "Attachments (read these files):\n- [Image #1]: {}",
            img.display()
        )),
        "{message}"
    );

    key(&mut app, KeyCode::Backspace, KeyModifiers::NONE);

    assert!(!app.compose.prompt.text().contains("[Image #1]"));
    assert!(!app.message().contains(&img.display().to_string()));
    assert_eq!(app.draft().files, [] as [(std::string::String, std::string::String); 0]);

    key(&mut app, KeyCode::Char('z'), KeyModifiers::CONTROL);

    assert!(app.message().contains(&img.display().to_string()));

    let _ = std::fs::remove_file(&img);
}

#[test]
fn ctrl_s_keeps_the_task_as_a_draft_and_starts_over() {
    let mut app = test_app();
    let dir = app.cfg.drafts.clone();

    // 0 text: 0 draft
    key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);

    assert_eq!(
        drafts::load(&dir, ""),
        [] as [crate::screens::start_screen::drafts::Draft; 0]
    );

    app.compose.field = Field::Title;
    type_text(&mut app, "idea for later");
    key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);

    assert!(app.outcome.is_none());

    // the form: empty; the draft: kept, listed, marked
    assert!(app.compose.title.text().is_empty() && app.compose.field == Field::Prompt);

    let all = drafts::load(&dir, &app.draft_selection.draft_id);

    assert_eq!(
        all.iter()
            .map(|draft| (draft.title.as_str(), draft.kept))
            .collect::<Vec<_>>(),
        [("idea for later", true)]
    );

    app.compose.field = Field::Drafts;
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);

    let text = dump(&mut app, 120, 40);

    // every draft saves itself: 0 "saved" label; the repo tabs open on "all"
    assert!(!text.contains("★") && text.contains(" all "), "{text}");

    // loaded and edited: it stays kept
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    type_text(&mut app, "!");
    let kept = drafts::load(&dir, "")
        .into_iter()
        .find(|draft| draft.title.starts_with("idea"))
        .unwrap();

    assert!(kept.kept, "{kept:?}");
}

#[test]
fn save_as_draft_button_and_menu_new_starts_empty() {
    let mut app = test_app();
    let dir = app.cfg.drafts.clone();

    // 0 drafts: the save button only
    let text = dump(&mut app, 120, 40);

    assert!(
        text.contains("save as draft") && !text.contains("view drafts"),
        "{text}"
    );

    type_text(&mut app, "first idea");
    app.compose.field = Field::Drafts;

    // ← with 0 drafts: stays on save; enter: kept, the form empty
    key(&mut app, KeyCode::Left, KeyModifiers::NONE);
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);

    assert_eq!(app.compose.prompt.text(), "");
    assert_eq!(
        drafts::load(&dir, &app.draft_selection.draft_id)
            .iter()
            .map(|draft| (draft.prompt.as_str(), draft.kept))
            .collect::<Vec<_>>(),
        [("first idea", true)]
    );
    assert!(dump(&mut app, 120, 40).contains("view drafts (1)"));

    // a loaded draft, then menu "n": the form empty, the draft kept in the list
    app.compose.field = Field::Drafts;
    key(&mut app, KeyCode::Left, KeyModifiers::NONE);
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);

    assert_eq!(app.compose.prompt.text(), "first idea");

    type_text(&mut app, " more");
    app.go_home(&(crate::screens::quick_menu::Home::New));

    assert!(app.compose.prompt.text().is_empty() && app.compose.title.text().is_empty());
    assert_eq!(
        app.draft_selection
            .drafts
            .iter()
            .map(|draft| draft.prompt.as_str())
            .collect::<Vec<_>>(),
        ["first idea more"]
    );

    // an empty form: "n" again, 0 new draft
    app.go_home(&(crate::screens::quick_menu::Home::New));

    assert_eq!(drafts::load(&dir, "").len(), 1);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn drafts_backup_list_load_delete() {
    let mut app = test_app();
    let dir = app.cfg.drafts.clone();

    // 0 text: 0 draft file, 0 drafts field
    assert_eq!(
        drafts::load(&dir, ""),
        [] as [crate::screens::start_screen::drafts::Draft; 0]
    );
    assert!(!dump(&mut app, 120, 40).contains("view drafts"));

    // every key: the draft file has the text
    app.compose.field = Field::Title;
    type_text(&mut app, "fix the build");

    assert_eq!(
        drafts::load(&dir, "")
            .iter()
            .map(|draft| draft.title.clone())
            .collect::<Vec<_>>(),
        ["fix the build"]
    );

    app.compose.field = Field::Prompt;
    type_text(&mut app, "- a");

    // enter continues the list: "- " comes by itself
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    type_text(&mut app, "b");

    assert_eq!(drafts::load(&dir, "")[0].prompt, "- a\n- b");

    // its own draft: not in its list
    assert_eq!(
        app.draft_selection.drafts,
        [] as [crate::screens::start_screen::drafts::Draft; 0]
    );

    // another codehead (the 1st one died): the draft shows, ↑ from the prompt reaches the field
    let mut restarted = app_with(Some(&dir));

    assert!(dump(&mut restarted, 120, 40).contains("view drafts (1)"));
    assert!(restarted.compose.field == Field::Prompt);

    key(&mut restarted, KeyCode::Up, KeyModifiers::NONE);

    assert!(restarted.compose.field == Field::Drafts);

    // enter: the dropdown; esc: back to the task (0 quit)
    key(&mut restarted, KeyCode::Enter, KeyModifiers::NONE);
    let text = dump(&mut restarted, 120, 40);

    assert!(
        text.contains(" drafts ") && text.contains("fix the build") && text.contains("d d: delete"),
        "{text}"
    );

    key(&mut restarted, KeyCode::Esc, KeyModifiers::NONE);

    assert!(restarted.draft_selection.drafts_menu.is_none() && restarted.outcome.is_none());

    // enter enter: loaded, the draft is this task's own now
    key(&mut restarted, KeyCode::Enter, KeyModifiers::NONE);
    key(&mut restarted, KeyCode::Enter, KeyModifiers::NONE);

    assert_eq!(
        (
            restarted.compose.title.text().as_str(),
            restarted.compose.prompt.text().as_str()
        ),
        ("fix the build", "- a\n- b")
    );
    assert!(restarted.draft_selection.drafts.is_empty() && restarted.compose.field == Field::Prompt);
    assert_eq!(drafts::load(&dir, "").len(), 1);

    // a 3rd codehead: d d deletes the draft, the field goes
    let mut third = app_with(Some(&dir));

    key(&mut third, KeyCode::Up, KeyModifiers::NONE);
    key(&mut third, KeyCode::Enter, KeyModifiers::NONE);
    key(&mut third, KeyCode::Char('d'), KeyModifiers::NONE);

    assert_eq!(third.draft_selection.drafts.len(), 1, "a 1st d only asks");

    key(&mut third, KeyCode::Char('d'), KeyModifiers::NONE);

    drafts_backup_list_load_delete_verify_old(&dir, third);
}

fn drafts_backup_list_load_delete_verify_old(dir: &std::path::Path, mut third: App) {
    assert!(
        third.draft_selection.drafts.is_empty()
            && third.draft_selection.drafts_menu.is_none()
            && third.compose.field == Field::Prompt
    );
    assert_eq!(
        drafts::load(dir, ""),
        [] as [crate::screens::start_screen::drafts::Draft; 0]
    );

    // a started thread drops its draft; an emptied task too
    type_text(&mut third, "x");

    assert_eq!(drafts::load(dir, "").len(), 1);

    key(&mut third, KeyCode::Backspace, KeyModifiers::NONE);

    assert_eq!(
        drafts::load(dir, ""),
        [] as [crate::screens::start_screen::drafts::Draft; 0]
    );

    type_text(&mut third, "y");
    third.drop_draft();

    assert_eq!(
        drafts::load(dir, ""),
        [] as [crate::screens::start_screen::drafts::Draft; 0]
    );

    // a started thread clears the form: the next new task starts empty, 0 old draft
    third.compose.field = Field::Prompt;
    type_text(&mut third, "the prompt");
    let old = third.draft_selection.draft_id.clone();

    third.clear_task();

    assert_eq!(
        (
            third.compose.title.text().as_str(),
            third.compose.prompt.text().as_str()
        ),
        ("", "")
    );
    assert!(
        third.note_list.selected.is_empty()
            && third.compose.files.is_empty()
            && third.compose.carry.is_empty()
            && third.compose.field == Field::Prompt
            && third.draft_selection.draft_id != old
    );
    assert_eq!(
        drafts::load(dir, ""),
        [] as [crate::screens::start_screen::drafts::Draft; 0]
    );

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn prompt_command_dropdown_inserts_a_file() {
    let mut app = test_app();

    app.compose.field = Field::Prompt;
    type_text(&mut app, "read >");
    let text = dump(&mut app, 120, 40);

    assert!(text.contains("┌ commands ") && text.contains("mention"), "{text}");

    // mention → files (of the test dir, 0 git) → the note file, by fuzzy text
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let mention = dump(&mut app, 120, 40);

    assert!(
        mention.contains(" mention ") && mention.contains("artifacts"),
        "{mention}"
    );

    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let files = dump(&mut app, 120, 40);

    assert!(
        files.contains(" mention › files ") && files.contains("ideas.md"),
        "{files}"
    );

    type_text(&mut app, "dply");
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);

    assert_eq!(app.compose.prompt.text(), "read file \"infra/deploy.md\" ");

    // esc on the dropdown: closed, 0 quit, the text stays
    type_text(&mut app, ">");
    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);

    assert!(app.outcome.is_none() && app.compose.screen == Screen::Compose);

    let closed = dump(&mut app, 120, 40);

    assert!(!closed.contains("┌ commands "), "{closed}");
}

#[test]
fn up_from_the_task_top_reaches_the_tabs() {
    let mut app = test_app();

    assert!(
        app.compose.screen == Screen::Compose
            && app.compose.field == Field::Prompt
            && app.draft_selection.drafts.is_empty()
    );

    // prompt → drafts row ("save as draft") → tabs
    key(&mut app, KeyCode::Up, KeyModifiers::NONE);

    assert!(app.compose.field == Field::Drafts && !app.tabs_focus);

    key(&mut app, KeyCode::Up, KeyModifiers::NONE);

    assert!(app.tabs_focus);
}

#[test]
fn the_drafts_dropdown_filters_by_repo_and_scrolls_with_the_wheel() {
    let mut app = test_app();
    let dir = app.cfg.drafts.clone();

    for (id, place, title) in [
        ("1-a", "alpha", "first"),
        ("2-b", "beta", "second"),
        ("3-a", "alpha", "third"),
    ] {
        let draft = crate::screens::start_screen::drafts::Draft {
            id: id.into(),
            place: place.into(),
            title: title.into(),
            ..Default::default()
        };

        drafts::save(&dir, &draft).unwrap();
    }

    app.open_drafts();
    let text = dump(&mut app, 120, 40);

    assert!(
        text.contains(" all ") && text.contains("alpha") && text.contains("beta") && text.contains("second"),
        "{text}"
    );

    // → alpha: the beta draft goes
    key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    let text = dump(&mut app, 120, 40);

    assert!(
        text.contains("first") && text.contains("third") && !text.contains("second"),
        "{text}"
    );

    // the wheel: the cursor up to the 1st alpha draft; enter loads it
    let row = app.preview.regions.draft_rows[0].0;

    app.mouse(MouseEvent {
        kind: MouseEventKind::ScrollUp,
        column: row.x + 1,
        row: row.y,
        modifiers: KeyModifiers::NONE,
    });
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);

    assert_eq!(app.compose.title.text(), "first");
}
