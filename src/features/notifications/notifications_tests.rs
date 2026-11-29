use super::*;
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

    assert!(panel.footer().contains("enter copy command"));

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
