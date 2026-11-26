use super::*;
use std::path::Path;

fn view() -> View {
    let (tx, _rx) = crate::infra::bus::channel();

    View::new("shiptest-0001", Path::new("/tmp"), "t", tx)
}

/// A failed check: its filtered failures go to the agent as a message, 0 commit box.
#[test]
fn a_failed_check_sends_its_failures_to_the_agent() {
    let mut view = view();

    view.shipping = true;
    view.shipped(Ok(Prepared::Failed {
        command: "just check".into(),
        digest: "error: x".into(),
    }));

    let toast = view.toast.take().map_or_else(String::new, |(text, _)| text);

    assert!(!view.shipping);
    assert!(toast.starts_with("ship: `just check` failed"), "{toast}");
}

/// The drafted message: the changes view with the message in its commit box.
#[test]
fn a_drafted_message_opens_the_changes_view() {
    let mut view = view();

    view.shipped(Ok(Prepared::Message("feat: x".into())));

    assert_eq!(view.panes.pane, Pane::Changes);
    assert!(
        view.toast
            .take()
            .is_some_and(|(text, _)| text.contains("enter commits"))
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
