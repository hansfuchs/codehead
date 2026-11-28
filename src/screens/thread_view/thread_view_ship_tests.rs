use super::*;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::path::Path;

fn view() -> View {
    let (tx, _rx) = crate::infra::bus::channel();

    View::new("shiptest-0001", Path::new("/tmp"), "t", tx)
}

/// A failed check: its filtered failures go to the agent as a message, 0 commit box.
#[test]
fn a_failed_check_sends_its_failures_to_the_agent() {
    let mut view = view();

    crate::domain::ship_status::begin("shiptest-0001", "`just check`");
    crate::domain::ship_status::end("shiptest-0001", crate::domain::ship_status::End::CheckFailed);
    view.shipped(Ok(Prepared::Failed {
        command: "just check".into(),
        digest: "error: x".into(),
    }));

    let toast = view.toast.take().map_or_else(String::new, |(text, _)| text);

    assert!(!crate::domain::ship_status::running("shiptest-0001"));
    assert!(toast.starts_with("ship: `just check` failed"), "{toast}");
}

/// The drafted message: the changes view with the message in its commit box.
#[test]
fn a_drafted_message_opens_the_changes_view() {
    let mut view = view();

    view.shipped(Ok(Prepared::Message {
        message: "feat: x".into(),
        lines: crate::domain::ship::Lines { added: 12, removed: 3 },
    }));

    assert_eq!(view.panes.pane, Pane::Changes);
    assert!(
        view.toast
            .take()
            .is_some_and(|(text, _)| text.contains("+12 −3 lines") && text.contains("ctrl+⏎ commits"))
    );
}

/// `> compact` asks the host; a running turn: 0 op.
#[test]
fn compact_goes_to_the_host() {
    let mut view = view();

    view.compact_sessions();

    assert_eq!(
        view.ops.borrow().last().map(|op| op["op"].clone()),
        Some(json!("compact"))
    );
}

#[test]
fn ctrl_enter_on_the_ship_command_ships_and_sends_0_message() {
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new("shipsend-0000", Path::new("/tmp"), "t", tx);

    std::fs::create_dir_all(store::thread_dir("shipsend-0000")).unwrap();
    store::Thread {
        id: "shipsend-0000".into(),
        ..store::Thread::new("t", "task", Path::new("/tmp"), vec!["ada".into()])
    }
    .save()
    .unwrap();

    for character in ">ship".chars() {
        view.key(KeyEvent::new(KeyCode::Char(character), KeyModifiers::NONE));
    }

    view.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL));

    assert!(
        crate::domain::ship_status::running("shipsend-0000")
            && view.prompt.pending.is_empty()
            && view.prompt.input.text().is_empty()
    );

    let _ = std::fs::remove_dir_all(store::thread_dir("shipsend-0000"));
}

#[test]
fn enter_on_the_ship_command_ships() {
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new("shipenter-0000", Path::new("/tmp"), "t", tx);

    std::fs::create_dir_all(store::thread_dir("shipenter-0000")).unwrap();
    store::Thread {
        id: "shipenter-0000".into(),
        ..store::Thread::new("t", "task", Path::new("/tmp"), vec!["ada".into()])
    }
    .save()
    .unwrap();

    for character in ">ship".chars() {
        view.key(KeyEvent::new(KeyCode::Char(character), KeyModifiers::NONE));
    }

    view.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    assert!(
        crate::domain::ship_status::running("shipenter-0000"),
        "{:?}",
        view.toast
    );

    // the state stays in view while the check runs (a toast: 3 s): the ship row above the prompt
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();

    terminal.draw(|frame| view.draw(frame)).unwrap();

    let rows: Vec<String> = (0..30)
        .map(|y| (0..100).map(|x| terminal.backend().buffer()[(x, y)].symbol()).collect())
        .collect();

    assert!(
        rows.iter()
            .any(|row| row.contains("ship: 0 check runs · 0s") || row.contains("ship: `just check` runs")),
        "0 ship row:\n{}",
        rows.join("\n")
    );

    let _ = std::fs::remove_dir_all(store::thread_dir("shipenter-0000"));
}
