//! What the panel takes for a git step (message, picks) goes only when the step starts and ends well.

use super::*;
use crate::domain::changes::commits::fixture::{self, oid, repo, sh};

fn ctrl_enter(view: &mut View) -> Act {
    view.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL))
}

fn click(view: &mut View, at: Rect) -> Act {
    view.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: at.x + 1,
        row: at.y,
        modifiers: KeyModifiers::NONE,
    })
}

/// The panel's cursor on the file PATH.
fn on_file(view: &mut View, path: &str) {
    draw(view, 140, 40);
    view.scm.at = view
        .scm
        .rows
        .iter()
        .position(|row| matches!(row, PRow::File(i, _) if view.changes.files[*i].path == path))
        .unwrap();
}

fn file_here(view: &View) -> Option<&str> {
    match view.scm.rows.get(view.scm.at) {
        Some(PRow::File(i, _)) => Some(&view.changes.files[*i].path),
        _ => None,
    }
}

#[test]
fn a_refused_step_keeps_the_message_and_the_picks() {
    let dir = repo("steps-refused");

    sh(&dir, "echo staged > y.txt && git add y.txt && echo draft > x.txt");
    let mut view = commit_view(&dir, "steps-refused");
    let (_running, rx) = crate::infra::bus::channel();

    view.operation_state.op = Some(rx);

    view.scm.msg.set_text("feat: mine");
    view.scm.msg_focus = true;
    ctrl_enter(&mut view);

    assert_eq!(view.scm.msg.text(), "feat: mine", "commit");

    view.scm.msg_focus = false;
    on_file(&mut view, "x.txt");
    view.scm.picked.insert("x.txt".into());
    press(&mut view, KeyCode::Char('s'));

    assert_eq!(view.scm.picked.len(), 1, "stage");

    let head = oid(&dir, "HEAD");

    view.scm.commit_picks.insert(head.clone());
    view.start_uncommit(vec![head.clone()], head);

    assert_eq!(view.scm.commit_picks.len(), 1, "uncommit");
    assert!(view.operation_state.prefill.is_none());

    fixture::drop(&dir);
}

#[test]
fn a_failed_commit_gives_the_message_back() {
    let dir = repo("steps-hook");

    sh(
        &dir,
        "mkdir hooks && printf '#!/bin/sh\\nexit 1\\n' > hooks/pre-commit && chmod +x hooks/pre-commit && git config core.hooksPath hooks && echo staged > y.txt && git add y.txt",
    );
    let mut view = commit_view(&dir, "steps-hook");

    draw(&mut view, 140, 40);
    view.scm.msg.set_text("feat: mine");
    view.scm.msg_focus = true;
    ctrl_enter(&mut view);
    wait_op(&mut view);

    assert_eq!(view.scm.msg.text(), "feat: mine");

    fixture::drop(&dir);
}

#[test]
fn a_draft_never_replaces_the_owners_text() {
    let dir = repo("steps-draft");
    let mut view = commit_view(&dir, "steps-draft");
    let (tx, rx) = crate::infra::bus::channel();

    view.scm.drafting = Some((String::new(), rx));
    view.scm.msg.set_text("my own");
    tx.send(Ok("drafted".into())).unwrap();
    draw(&mut view, 140, 40);

    assert_eq!(view.scm.msg.text(), "my own");

    fixture::drop(&dir);
}

#[test]
fn a_stage_step_leaves_the_running_push() {
    let dir = repo("steps-push");

    sh(&dir, "echo draft > x.txt");
    let mut view = commit_view(&dir, "steps-push");

    view.pushing = vec![oid(&dir, "HEAD")];

    on_file(&mut view, "x.txt");
    press(&mut view, KeyCode::Char('s'));
    wait_op(&mut view);

    assert_eq!(view.pushing.len(), 1);

    fixture::drop(&dir);
}

#[test]
fn the_cursor_and_an_armed_delete_stay_on_their_item() {
    let dir = repo("steps-cursor");

    sh(&dir, "echo draft > x.txt");
    let mut view = commit_view(&dir, "steps-cursor");

    on_file(&mut view, "x.txt");
    sh(&dir, "seq 1 900 > a.txt && seq 1 900 > b.txt && seq 1 900 > y.txt");
    view.refresh(true);
    wait_read(&mut view);
    draw(&mut view, 140, 40);

    assert_eq!(file_here(&view), Some("x.txt"));

    view.del_prev = Some("comment 1".into());

    assert!(
        !view.del_armed(Some("comment 2".into())),
        "the row holds another item now"
    );

    view.del_prev = view.del.take();

    assert!(view.del_armed(Some("comment 2".into())));

    fixture::drop(&dir);
}

#[test]
fn m_opens_no_message_box_on_a_pull_request() {
    let dir = repo("steps-pr");
    let mut view = View::for_pr(&crate::infra::gh::PrRef::new("o/r", 1), &dir);

    view.scm.focus = true;
    press(&mut view, KeyCode::Char('m'));

    assert!(!view.scm.msg_focus);

    view.scm.focus = false;
    press(&mut view, KeyCode::Char('m'));

    assert!(!view.scm.msg_focus);

    fixture::drop(&dir);
}

#[test]
fn a_click_on_the_message_box_ends_the_filter_typing() {
    let dir = repo("steps-filter");

    sh(&dir, "echo draft > x.txt");
    let mut view = commit_view(&dir, "steps-filter");

    draw(&mut view, 140, 40);
    view.filter_state.filtering = true;
    let message = view.scm.msg_rect;

    click(&mut view, message);

    assert!(!view.filter_state.filtering);
    assert!(view.scm.msg_focus);

    fixture::drop(&dir);
}

#[test]
fn push_names_the_stopped_step_and_its_menu() {
    let dir = repo("steps-stopped");
    let mut view = commit_view(&dir, "steps-stopped");

    view.changes.stopped = Some(Vec::new());

    let Act::Toast(note) = view.ask_push_all() else {
        panic!("0 toast")
    };

    assert!(note.contains("rebase stopped") && note.contains("ctrl+."), "{note}");

    fixture::drop(&dir);
}

/// A clean checkout's view with all changes shown in the review's place.
fn with_peek(dir: &std::path::Path, id: &str) -> View {
    let mut view = commit_view(dir, id);

    view.refresh(true);
    wait_read(&mut view);
    draw(&mut view, 140, 40);
    wait_read(view.peek.as_mut().expect("all changes"));
    draw(&mut view, 140, 40);

    view
}

#[test]
fn an_open_comment_keeps_all_changes_open_when_a_file_changes() {
    let dir = repo("steps-peek");
    let mut view = with_peek(&dir, "steps-peek");

    view.focus_panel(false);
    press(&mut view, KeyCode::Char('j'));
    press(&mut view, KeyCode::Char('c'));

    assert!(view.typing(), "the comment box is open");

    press(&mut view, KeyCode::Char('h'));
    sh(&dir, "echo draft > x.txt");
    view.refresh(true);
    wait_read(&mut view);

    assert!(view.peek.as_ref().is_some_and(|peek| peek.typing()));

    // the modal covers the panel as well: a click there goes to it
    draw(&mut view, 140, 40);
    let panel = view.scm.rect;

    click(&mut view, panel);

    assert!(view.typing(), "still open");

    view.peek.as_mut().unwrap().modal_state.modal = None;
    view.poll();

    assert!(view.peek.is_none(), "the owner is done: the new changes show");

    fixture::drop(&dir);
}

#[test]
fn the_filter_in_all_changes_is_its_own() {
    let dir = repo("steps-peek-filter");
    let mut view = with_peek(&dir, "steps-peek-filter");

    view.focus_panel(false);
    view.key(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));

    assert!(!view.filter_state.filtering);
    assert!(view.peek.as_ref().unwrap().filter_state.filtering);

    press(&mut view, KeyCode::Char('x'));
    press(&mut view, KeyCode::Left);

    assert!(
        view.peek.as_ref().is_some_and(|peek| peek.filter_state.filtering),
        "← moves in the text"
    );
    assert!(!view.scm.focus);

    fixture::drop(&dir);
}
