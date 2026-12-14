use super::*;

/// Repo tabs over cards and this screen's rows; the claude view: the sessions of the repo.
#[test]
fn threads_tab_repo_tabs_and_the_claude_view() {
    crate::engine::flows::fixtures::install();

    let mut app = test_app();

    app.thread_list.worktrees = Some(Vec::new());
    app.thread_list.sessions = vec![
        Session {
            id: "s1".into(),
            title: "claude work".into(),
            cwd: "/x/alpha".into(),
            repo: Some("/x/alpha".into()),
            ..Default::default()
        },
        Session {
            id: "s2".into(),
            title: "beta work".into(),
            cwd: "/x/beta".into(),
            repo: Some("/x/beta".into()),
            ..Default::default()
        },
    ];
    app.thread_list.tlist.set_cards(vec![
        card("one", |card| card.repo = Some("/x/alpha".into())),
        card("two", |card| card.repo = Some("/x/beta".into())),
        card("three", |card| card.repo = Some("/x/beta".into())),
    ]);
    app.switch_tab(Tab::Threads);
    app.tabs_focus = false;
    let text = dump(&mut app, 120, 40);
    let row = text.lines().find(|line| line.contains("repo ")).expect("repo tabs");

    assert!(
        row.contains(" beta ") && row.contains(" alpha ") && row.contains(" all "),
        "{row}"
    );

    // →: the 1st repo (beta: most rows), →: alpha
    key(&mut app, KeyCode::Right, KeyModifiers::NONE);

    assert_eq!(app.thread_list.tlist.visible().len(), 2);

    key(&mut app, KeyCode::Right, KeyModifiers::NONE);

    assert_eq!(app.thread_list.tlist.visible().len(), 1);

    // ↑: the status tabs, ↑: the view tabs; →→→: claude; ↓: its rows (alpha's session only)
    key(&mut app, KeyCode::Up, KeyModifiers::NONE);

    assert_eq!(app.thread_list.tlist.focus, crate::features::thread_list::Focus::Status);

    key(&mut app, KeyCode::Up, KeyModifiers::NONE);

    for _ in 0..3 {
        key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    }

    key(&mut app, KeyCode::Down, KeyModifiers::NONE);

    assert_eq!(app.thread_list.tlist.view, crate::features::thread_list::View::Claude);
    assert_eq!(app.n_threads(), 1);
    assert_eq!(
        app.current_session().map(|session| session.id.clone()),
        Some("s1".to_string())
    );

    let claude_view = dump(&mut app, 120, 40);

    assert!(
        claude_view.contains("claude work") && !claude_view.contains("beta work"),
        "{claude_view}"
    );

    // ↑ on its top row: the view tabs again
    key(&mut app, KeyCode::Up, KeyModifiers::NONE);

    assert_eq!(app.thread_list.tlist.focus, crate::features::thread_list::Focus::Views);
}

/// The preview of a card: the full read of its thread (title, not the dir).
#[test]
fn a_card_preview_uses_the_threads_full_read() {
    crate::engine::flows::fixtures::install();

    let mut app = test_app();
    let worktree = Worktree {
        path: "/project".into(),
        branch: "in place".into(),
        linked: false,
        unpushed: 0,
        when: "1m".into(),
        repo: None,
        thread: Some(threads::Thread {
            id: "a1".into(),
            title: "fix latency".into(),
            state: "open".into(),
            live: 1,
            updated: 0,
            worktree: None,
            branch: None,
            dir: Some("/project".into()),
            ..Default::default()
        }),
    };

    app.thread_list
        .tpreview
        .insert(worktree.key(), crate::ui::worktree_preview::preview_header(&worktree));
    app.thread_list.worktrees = Some(vec![worktree]);
    app.thread_list
        .tlist
        .set_cards(vec![card("a1", |card| card.title = "fix latency".into())]);
    app.switch_tab(Tab::Threads);
    let mut terminal = Terminal::new(TestBackend::new(100, 36)).unwrap();

    terminal.draw(|frame| app.draw(frame)).unwrap();
    let buffer = terminal.backend().buffer();
    let line = |y| (0..100).map(|x| buffer[(x, y)].symbol()).collect::<String>();

    assert!(line(app.preview.regions.preview.y).contains("fix latency"));
    assert!(!line(app.preview.regions.preview.y).contains("in place"));
}

#[test]
fn the_flows_tab_draws_the_rail_with_its_arcs() {
    crate::engine::flows::fixtures::install();

    let mut app = test_app();

    // settings (alt+5), ↓: its rail; ↓ to its last entry: trackers; ↑: flows
    key(&mut app, KeyCode::Char('5'), KeyModifiers::ALT);
    key(&mut app, KeyCode::Down, KeyModifiers::NONE);

    for _ in 0..12 {
        key(&mut app, KeyCode::Down, KeyModifiers::NONE);
    }

    assert_eq!(app.tab, Tab::Settings);

    key(&mut app, KeyCode::Up, KeyModifiers::NONE);

    assert_eq!(app.tab, Tab::Flows);
    assert!(
        dump(&mut app, 130, 30).contains(" flows "),
        "the settings' rail shows the section"
    );

    // →: the keys in the editor; ↓ past the 4 built-ins and chore: new feature, its gate and loop
    key(&mut app, KeyCode::Right, KeyModifiers::NONE);

    for _ in 0..5 {
        key(&mut app, KeyCode::Down, KeyModifiers::NONE);
    }

    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let screen = dump(&mut app, 130, 30);

    println!("--- flows\n{screen}");

    assert!(
        screen.contains(" flows ") && screen.contains("new feature") && screen.contains("plan approval"),
        "{screen}"
    );
    assert!(
        screen.contains("◀") && screen.contains("changes") && screen.contains("↺"),
        "{screen}"
    );

    key(&mut app, KeyCode::Char('a'), KeyModifiers::NONE);

    for letter in "rev".chars() {
        key(&mut app, KeyCode::Char(letter), KeyModifiers::NONE);
    }

    let screen = dump(&mut app, 130, 30);

    println!("--- picker\n{screen}");

    assert!(
        screen.contains("one-off: rev") && screen.contains("peer-review"),
        "{screen}"
    );
}

#[test]
fn screens() {
    crate::engine::flows::fixtures::install();

    let mut app = test_app();

    app.compose.field = Field::Title;

    for letter in "Fix deploy".chars() {
        key(&mut app, KeyCode::Char(letter), KeyModifiers::NONE);
    }

    // title → repo → flow → agents → notes, enter: the notes picker
    for _ in 0..4 {
        key(&mut app, KeyCode::Down, KeyModifiers::NONE);
    }

    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    println!("--- notes picker\n{}", dump(&mut app, 130, 16));
    key(&mut app, KeyCode::Down, KeyModifiers::NONE);
    key(&mut app, KeyCode::Char(' '), KeyModifiers::NONE);
    key(&mut app, KeyCode::Char('i'), KeyModifiers::CONTROL);
    println!("--- quick\n{}", dump(&mut app, 100, 22));
    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    app.compose.field = Field::Prompt;
    app.paste("line one\nline two");
    println!("--- compose\n{}", dump(&mut app, 100, 22));
    println!("--- message\n{}", app.message());
    key(&mut app, KeyCode::Char('2'), KeyModifiers::ALT);
    println!("--- threads\n{}", dump(&mut app, 120, 14));
    key(&mut app, KeyCode::Char('3'), KeyModifiers::NONE);

    assert!(app.tab == Tab::Threads, "0 number keys for tabs");

    key(&mut app, KeyCode::Char('4'), KeyModifiers::ALT);
    println!("--- agents\n{}", dump(&mut app, 120, 14));
    key(&mut app, KeyCode::Char('n'), KeyModifiers::NONE);
    println!("--- new agent\n{}", dump(&mut app, 120, 42));

    for _ in 0..F_SPRITE {
        key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    }

    key(&mut app, KeyCode::Char('r'), KeyModifiers::NONE);
    println!("--- sprite field\n{}", dump(&mut app, 120, 42));

    // an edited form: esc asks first
    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);

    assert!(matches!(app.overlays.modal, Some(Modal::Confirm { .. })));

    key(&mut app, KeyCode::Char('y'), KeyModifiers::NONE);

    assert!(app.overlays.modal.is_none());
    assert!(app.message().starts_with("Fix deploy\n\nRead these notes first:\n- "));
    assert!(app.message().ends_with("\nline one\nline two"));

    let _ = std::fs::remove_dir_all(&app.cfg.notes);
}
