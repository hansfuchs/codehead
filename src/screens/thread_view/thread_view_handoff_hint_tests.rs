use super::*;
use std::path::Path;

fn turn_end(ctx: u64, window: u64) -> store::Event {
    store::Event {
        ts: 1,
        agent: Some("ada".into()),
        kind: store::Kind::TurnEnd {
            cost: 0.0,
            input: 0,
            output: 0,
            cache_read: 0,
            cache_write: 0,
            ctx,
            window,
            ms: 0,
            error: None,
        },
    }
}

#[test]
fn a_context_past_40_percent_suggests_a_handoff_once() {
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new("hinttest-0001", Path::new("/tmp"), "t", tx);

    // below the mark, an unknown window: 0 hint
    hint_handoff(&mut view, &turn_end(70_000, 200_000));
    hint_handoff(&mut view, &turn_end(150_000, 0));

    assert!(view.toast.is_none());

    hint_handoff(&mut view, &turn_end(90_000, 200_000));

    let toast = view.toast.take().map_or_else(String::new, |(text, _)| text);

    assert!(
        toast.starts_with("ada at 45 % context") && toast.contains("> handoff"),
        "{toast}"
    );

    hint_handoff(&mut view, &turn_end(120_000, 200_000));

    assert!(view.toast.is_none(), "once per view");
}
