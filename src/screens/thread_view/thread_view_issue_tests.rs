use std::path::Path;

use super::super::{KeyCode, KeyEvent, KeyModifiers, View};
use crate::domain::issues::Poll;
use crate::features::chat::Item;
use crate::infra::trackers::{Comment, Phase};

fn view() -> View {
    let (tx, _rx) = crate::infra::bus::channel();

    View::new("issuetest-0001", Path::new("/tmp"), "t", tx)
}

fn poll(comments: usize) -> Poll {
    Poll {
        chain: "issuetest-0001".into(),
        label: "GitHub #12".into(),
        comments: (0..comments)
            .map(|i| Comment {
                id: format!("c{i}"),
                author: "ana".into(),
                body: format!("note {i}"),
                created: String::new(),
            })
            .collect(),
        moved: Some(Phase::Review),
        error: None,
    }
}

fn notes(view: &View) -> Vec<String> {
    view.thread
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Note(note) => Some(note.head.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_poll_toasts_the_move_and_shows_new_comments_as_a_muted_row() {
    let mut view = view();

    view.take_issue(poll(2));

    let toast = view.toast.take().map_or_else(String::new, |(text, _)| text);

    assert_eq!(toast, "GitHub #12: in review");
    assert_eq!(
        notes(&view),
        ["GitHub #12: 2 new comments · ctrl+.: send to the lead / dismiss"]
    );
}

#[test]
fn a_poll_without_comments_adds_0_rows() {
    let mut view = view();

    view.take_issue(poll(0));

    assert_eq!(notes(&view), Vec::<String>::new());
}

/// Ctrl+. in the prompt, then the menu row whose label ends with ENDING.
fn run_menu_row(view: &mut View, ending: &str) {
    view.open_ctx();

    let row = view
        .ctx
        .as_ref()
        .and_then(|menu| menu.items.iter().position(|item| item.label.ends_with(ending)))
        .unwrap_or_else(|| panic!("0 row '{ending}'"));

    for _ in 0..row {
        view.key_global(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    }

    view.key_global(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
}

#[test]
fn ctrl_dot_sends_the_comments_to_the_lead_once() {
    let mut view = view();

    view.take_issue(poll(1));
    run_menu_row(&mut view, "send the new comments to the lead");

    let sent = view.prompt.pending.last().map(|pending| pending.text.clone());

    assert_eq!(sent.as_deref(), Some("New comments on GitHub #12:\n- ana: note 0"));
    assert_eq!(notes(&view), Vec::<String>::new());
    assert_eq!(view.issue_items().len(), 0, "0 comments left: 0 menu rows");
}

#[test]
fn ctrl_dot_dismisses_the_comments_without_a_message() {
    let mut view = view();

    view.take_issue(poll(2));
    run_menu_row(&mut view, "dismiss the new comments");

    assert_eq!((view.prompt.pending.len(), notes(&view).len()), (0, 0));
    assert!(view.ctx.is_none());
}

/// A comment names bob: the comments still go to the lead alone.
#[test]
fn the_comments_go_to_the_lead_whoever_they_name() {
    let mut view = view();

    view.agents.members = vec!["ada".into(), "bob".into()];

    let mut news = poll(1);

    news.comments[0].body = "ask @bob".into();
    view.take_issue(news);
    run_menu_row(&mut view, "send the new comments to the lead");

    let sent = view.ops.borrow().iter().find(|op| op["op"] == "prompt").cloned();

    assert_eq!(sent.unwrap()["to"], serde_json::json!(["ada"]));
}
