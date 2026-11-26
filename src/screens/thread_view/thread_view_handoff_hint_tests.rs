use super::*;
use std::path::Path;

fn flow(op: &str, ts: u64) -> store::Event {
    store::Event {
        ts,
        agent: Some("ada".into()),
        kind: store::Kind::Flow {
            op: op.into(),
            text: "flow concept".into(),
        },
    }
}

#[test]
fn a_finished_flow_suggests_a_handoff_once() {
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new("hinttest-0001", Path::new("/tmp"), "t", tx);
    let now = crate::engine::now_ms();

    // another flow line, an old finish (the log the view opened on): 0 hint
    hint_handoff(&mut view, &flow("step", now));
    hint_handoff(&mut view, &flow("finished", now - 120_000));

    assert!(view.toast.is_none());

    hint_handoff(&mut view, &flow("finished", now));

    let toast = view.toast.take().map_or_else(String::new, |(text, _)| text);

    assert!(
        toast.starts_with("ada finished its flow") && toast.contains("> handoff"),
        "{toast}"
    );

    hint_handoff(&mut view, &flow("finished", now));

    assert!(view.toast.is_none(), "once per view");
}
