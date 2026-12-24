use super::*;
use crate::engine::store;
use crate::features::thread_list::tests::{card, screen};
use crate::features::thread_list::{Act, Form, FormOut, Mode};
use ratatui::crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

fn saved(tag: &str) -> store::Thread {
    let thread = store::Thread::new(tag, "task", &std::env::temp_dir(), vec!["ada".into()]);

    thread.save().unwrap();
    thread
}

fn end(act: Act, home: bool) -> JobEnd {
    JobEnd {
        act,
        home,
        text: "done".into(),
        err: false,
        held: Vec::new(),
    }
}

/// 2 jobs at once: each end counts, and the 1st end keeps the 2nd job's cards moved.
#[test]
fn each_of_two_jobs_reports_its_end() {
    let mut list = ThreadList::new(Mode::Switch, None, None, vec![card("a", |_| {}), card("b", |_| {})]);
    let (first, first_rx) = crate::infra::bus::channel();
    let (second, second_rx) = crate::infra::bus::channel();

    list.job_state.jobs = vec![first_rx, second_rx];
    first.send(end(Act::Archive, false)).unwrap();

    assert!(list.poll_jobs());
    assert!(list.at_work() && !list.take_home());

    second.send(end(Act::Delete, true)).unwrap();

    assert!(list.poll_jobs());
    assert!(!list.at_work() && list.take_home());
    assert!(!list.take_home(), "once");
}

/// A held question comes at a draw: a key typed before it was on the screen never answers it.
#[test]
fn a_question_not_drawn_yet_takes_no_yes() {
    let mut list = ThreadList::new(Mode::Switch, None, None, vec![card("a", |_| {})]);

    list.finish(JobEnd {
        held: vec![("a".into(), vec!["branch a: 1 commit".into()])],
        ..end(Act::Delete, false)
    });

    assert!(list.job_state.pending.is_none());

    let text = screen(&mut list, 120, 30);

    assert!(
        text.contains("delete anyway?") && text.contains("branch a: 1 commit"),
        "{text}"
    );
}

/// What the owner did not touch in the form keeps the value it got meanwhile.
#[test]
fn a_form_save_keeps_the_changes_made_meanwhile() {
    let thread = saved("form-merge");
    let mut form = Form::open(&thread.id, &[], &["ada".into(), "bob".into()]).unwrap();

    store::update(&thread.id, |record| {
        record.title = "renamed by an agent".into();
        record.agents.push("cleo".into());
    })
    .unwrap();

    for (name, on) in &mut form.agents {
        *on |= name == "bob";
    }

    let FormOut::Save(_, edit) = form.save() else {
        panic!("saved")
    };

    assert_eq!(edit.title, "renamed by an agent");
    assert_eq!(edit.agents, ["ada", "bob", "cleo"]);

    let _ = store::delete(&thread.id);
}

/// More agents than rows: the box scrolls to the focused row, and the error is in its border.
#[test]
fn a_long_form_shows_the_focused_row_and_the_error() {
    let thread = saved("form-scroll");
    let roster: Vec<String> = (0..30).map(|i| format!("agent-{i:02}")).collect();
    let mut list = ThreadList::new(Mode::Switch, None, None, Vec::new());
    let mut form = Form::open(&thread.id, &[], &roster).unwrap();

    form.error = Some("1 agent at least".into());
    list.form = Some(form);

    let top = screen(&mut list, 100, 20);

    assert!(top.contains("form-scroll") && !top.contains("agent-29"), "{top}");

    let form = list.form.as_mut().unwrap();

    form.row = form.access_row() - 1;

    let text = screen(&mut list, 100, 20);

    assert!(text.contains("agent-29") && text.contains("1 agent at least"), "{text}");

    let form = list.form.as_mut().unwrap();

    form.row = form.access_row();

    assert!(screen(&mut list, 100, 20).contains("access  "));

    let _ = store::delete(&thread.id);
}

/// A right click on a card outside the picks acts on that card only.
#[test]
fn a_right_click_outside_the_picks_drops_them() {
    let mut list = ThreadList::new(Mode::Switch, None, None, vec![card("a", |_| {}), card("b", |_| {})]);

    list.sel.insert("a".into());
    screen(&mut list, 120, 30);

    let at = list
        .visible()
        .iter()
        .position(|&card| list.cards[card].id == "b")
        .unwrap();
    let (rect, _) = *list.hit_regions.rows.iter().find(|(_, row)| *row == at).unwrap();

    list.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Right),
        column: rect.x + 1,
        row: rect.y,
        modifiers: KeyModifiers::NONE,
    });

    let ids: Vec<String> = list.targets().into_iter().map(|card| card.id).collect();

    assert_eq!(ids, ["b"]);
}
