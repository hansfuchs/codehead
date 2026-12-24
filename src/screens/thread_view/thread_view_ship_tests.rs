use super::*;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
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
    let failed = crate::domain::ship_status::End::CheckFailed("`just check` failed: error: x".into());

    crate::domain::ship_status::end("shiptest-0001", failed);

    // the ship's view is gone: the next one of the thread sends them, once
    view.send_failures();
    view.send_failures();

    let sent: Vec<&str> = view
        .prompt
        .pending
        .iter()
        .map(|pending| pending.text.as_str())
        .collect();

    assert_eq!(sent, ["`just check` failed: error: x"]);

    let toast = view.toast.take().map_or_else(String::new, |(text, _)| text);

    assert!(!crate::domain::ship_status::running("shiptest-0001"));
    assert!(toast.starts_with("commit: the check failed"), "{toast}");
}

/// The drafted message: the changes view with the message in its commit box.
#[test]
fn a_drafted_message_opens_the_changes_view() {
    let mut view = view();

    view.shipped(Ok(Prepared::Message {
        message: "feat: x".into(),
        lines: crate::domain::ship::Lines { added: 12, removed: 3 },
        others: 0,
    }));

    assert_eq!(view.panes.pane, Pane::Changes);
    assert!(
        view.toast
            .take()
            .is_some_and(|(text, _)| text.contains("+12 −3 lines") && text.contains("ctrl+enter commits"))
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

/// A saved thread ID on /tmp, its changes panel in focus, the panel's menu open.
fn menu_view(id: &str) -> View {
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new(id, Path::new("/tmp"), "t", tx);

    std::fs::create_dir_all(store::thread_dir(id)).unwrap();
    store::Thread {
        id: id.into(),
        ..store::Thread::new("t", "task", Path::new("/tmp"), vec!["ada".into()])
    }
    .save()
    .unwrap();

    view.key(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::ALT));
    screen(&mut view);
    view.key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT));
    view.key(KeyEvent::new(KeyCode::Char('.'), KeyModifiers::CONTROL));

    view
}

fn screen(view: &mut View) -> Vec<String> {
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();

    terminal.draw(|frame| view.draw(frame)).unwrap();

    (0..30)
        .map(|y| (0..100).map(|x| terminal.backend().buffer()[(x, y)].symbol()).collect())
        .collect()
}

/// The changes panel's menu: `w` runs commit thread (0 question); its row above the prompt.
#[test]
fn w_in_the_changes_menu_commits_the_thread() {
    let mut view = menu_view("shipkey-0000");
    let rows = screen(&mut view);

    assert!(
        rows.iter().any(|row| row.contains("commit thread")) && rows.iter().any(|row| row.contains("commit all")),
        "{}",
        rows.join("\n")
    );

    view.key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE));

    assert!(crate::domain::ship_status::running("shipkey-0000"), "{:?}", view.toast);

    let rows = screen(&mut view);

    assert!(
        rows.iter()
            .any(|row| row.contains("commit: 0 check runs · 0s") || row.contains("commit: `just check` runs")),
        "0 commit row:\n{}",
        rows.join("\n")
    );

    let _ = std::fs::remove_dir_all(store::thread_dir("shipkey-0000"));
}

/// Commit all commits other threads' files: the 1st click arms its row, the 2nd runs it.
#[test]
fn a_click_on_commit_all_asks_first_then_commits() {
    let mut view = menu_view("shipclick-0000");
    let rows = screen(&mut view);

    let (y, x) = rows
        .iter()
        .enumerate()
        .find_map(|(y, row)| {
            Some((
                y,
                row.split("commit all").next().filter(|_| row.contains("commit all"))?,
            ))
        })
        .map(|(y, before)| (y, before.chars().count() + 1))
        .expect("a commit all row");

    let click = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: u16::try_from(x).unwrap(),
        row: u16::try_from(y).unwrap(),
        modifiers: KeyModifiers::NONE,
    };

    view.mouse(click);
    screen(&mut view);
    let armed = crate::domain::ship_status::running("shipclick-0000");

    view.mouse(click);

    assert!(!armed, "the 1st click only arms the row");
    assert!(
        crate::domain::ship_status::running("shipclick-0000"),
        "{:?}",
        view.toast
    );

    let _ = std::fs::remove_dir_all(store::thread_dir("shipclick-0000"));
}
