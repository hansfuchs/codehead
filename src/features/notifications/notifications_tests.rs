use super::*;
use ratatui::crossterm::event::KeyModifiers;

#[test]
fn panel_moves_and_jumps() {
    let note = |thread: &str| Note {
        thread: thread.into(),
        title: thread.into(),
        dir: PathBuf::new(),
        kind: Kind::Done,
        agents: vec![],
        ts: 1,
        text: String::new(),
        comment: String::new(),
    };
    let mut panel = Panel {
        notes: vec![note("a"), note("b")],
        ..Default::default()
    };

    assert!(matches!(panel.key(KeyEvent::from(KeyCode::Down)), Pick::Stay));
    assert!(matches!(panel.key(KeyEvent::from(KeyCode::Enter)), Pick::Jump(x) if x.thread == "b"));
    assert!(matches!(
        panel.key(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::CONTROL)),
        Pick::Close
    ));
}

#[test]
fn enter_on_a_system_note_copies_its_command_and_stays() {
    let system = Note {
        thread: String::new(),
        title: "2 optional tools missing".into(),
        dir: PathBuf::new(),
        kind: Kind::System,
        agents: vec![],
        ts: 1,
        text: "yazi, rtk → codehead tools".into(),
        comment: "codehead tools".into(),
    };
    let mut panel = Panel {
        notes: vec![system],
        ..Default::default()
    };

    assert!(panel.footer().contains("enter: copy command"));

    let pick = panel.key(KeyEvent::from(KeyCode::Enter));

    assert!(matches!(pick, Pick::Stay), "0 thread to jump to");
    assert!(panel.footer().contains("codehead tools"), "{}", panel.footer());

    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 12)).unwrap();

    terminal.draw(|frame| panel.draw(frame, frame.area())).unwrap();
    let screen: String = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect();

    assert!(
        screen.contains("⚙ system") && screen.contains("yazi, rtk → codehead tools"),
        "{screen}"
    );
}

fn note_of(kind: Kind, thread: &str) -> Note {
    Note {
        thread: thread.into(),
        title: thread.into(),
        dir: PathBuf::new(),
        kind,
        agents: vec!["ada".into(), "zed".into()],
        ts: 1,
        text: String::new(),
        comment: String::new(),
    }
}

fn drawn(panel: &mut Panel, width: u16) -> String {
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, 16)).unwrap();

    terminal.draw(|frame| panel.draw(frame, frame.area())).unwrap();

    let buffer = terminal.backend().buffer().clone();

    (0..16)
        .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect::<String>() + "\n")
        .collect()
}

#[test]
fn the_header_shows_the_count_only_in_yellow_with_0_icon() {
    let notes = [note_of(Kind::Done, "a"), note_of(Kind::Error, "b")];

    let two = badge(&notes);
    let one = badge(&notes[..1]);

    assert_eq!(two[0].content, "2 notifications", "notes, not agents; 0 kind, 0 icon");
    assert_eq!(two[0].style.fg, Some(theme::pal().attention()));
    assert_eq!(one[0].content, "1 notification");
    assert_eq!(badge(&[]), Vec::new());
}

#[test]
fn left_and_right_filter_the_list_by_the_kinds_with_a_note() {
    let mut panel = Panel {
        notes: vec![
            note_of(Kind::Done, "done-1"),
            note_of(Kind::Ask, "ask-1"),
            note_of(Kind::Done, "done-2"),
        ],
        ..Default::default()
    };
    let screen = drawn(&mut panel, 80);

    assert!(screen.contains("all 3 · question 1 · done 2"), "{screen}");
    assert!(screen.contains("←→: filter"), "{screen}");

    // →: the most urgent kind first; its note only
    panel.key(KeyEvent::from(KeyCode::Right));
    let screen = drawn(&mut panel, 80);

    assert_eq!(panel.filter, Some(Kind::Ask));
    assert!(screen.contains("ask-1") && !screen.contains("done-1"), "{screen}");
    assert!(matches!(panel.key(KeyEvent::from(KeyCode::Enter)), Pick::Jump(note) if note.thread == "ask-1"));

    // →: the next kind; ↓ enter: its 2nd note
    panel.key(KeyEvent::from(KeyCode::Right));
    panel.key(KeyEvent::from(KeyCode::Down));
    panel.key(KeyEvent::from(KeyCode::Down));

    assert_eq!(panel.filter, Some(Kind::Done));
    assert!(matches!(panel.key(KeyEvent::from(KeyCode::Enter)), Pick::Jump(note) if note.thread == "done-2"));

    // → round to all; ←: the last kind
    panel.key(KeyEvent::from(KeyCode::Right));

    assert_eq!(panel.filter, None);

    panel.key(KeyEvent::from(KeyCode::Left));

    assert_eq!(panel.filter, Some(Kind::Done));

    // a narrow panel: the filter in use only
    let screen = drawn(&mut panel, 24);

    assert!(screen.contains("← done 2 →"), "{screen}");
}

#[test]
fn notes_of_1_kind_show_0_filter_row() {
    let mut panel = Panel {
        notes: vec![note_of(Kind::Done, "a"), note_of(Kind::Done, "b")],
        ..Default::default()
    };
    let screen = drawn(&mut panel, 80);

    assert!(!screen.contains("all 2"), "{screen}");

    panel.key(KeyEvent::from(KeyCode::Right));

    assert_eq!(panel.filter, None);
}

#[test]
fn the_open_panel_dims_the_rest_of_the_screen_like_the_quick_menu() {
    let mut panel = Panel {
        notes: vec![note_of(Kind::Done, "a")],
        ..Default::default()
    };
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 16)).unwrap();
    let screen = ratatui::layout::Rect::new(0, 0, 80, 16);
    let mut expected = ratatui::buffer::Buffer::empty(screen);

    expected.set_string(0, 12, "the screen below", theme::text());
    theme::dim(&mut expected, screen);

    terminal
        .draw(|frame| {
            frame.buffer_mut().set_string(0, 12, "the screen below", theme::text());
            panel.draw(frame, frame.area());
        })
        .unwrap();

    let buffer = terminal.backend().buffer();

    assert_eq!(buffer[(0, 12)].symbol(), "t");
    assert_eq!(buffer[(0, 12)].style(), expected[(0, 12)].style());
    assert_ne!(buffer[(0, 12)].style().fg, theme::text().fg);
}

#[test]
fn a_click_on_a_filter_picks_it_only_a_click_beside_the_panel_closes_it() {
    let mut panel = Panel {
        notes: vec![note_of(Kind::Done, "done-1"), note_of(Kind::Ask, "ask-1")],
        ..Default::default()
    };

    drawn(&mut panel, 80);
    let (done, filter) = panel.filters[2];

    assert!(matches!(panel.click(done.as_position()), Pick::Stay));
    assert!(filter.is_some() && panel.filter == filter);

    assert!(
        matches!(panel.click(panel.area.as_position()), Pick::Stay),
        "the border"
    );
    assert!(matches!(panel.click(ratatui::layout::Position::new(0, 0)), Pick::Close));
}
