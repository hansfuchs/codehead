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

#[test]
fn the_prompt_waits_for_the_handoff_document_then_takes_it() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let old = store::Thread::new("fix deploy", "task", Path::new("/tmp"), vec!["ada".into()]);

    std::fs::create_dir_all(store::thread_dir(&old.id)).unwrap();
    old.save().unwrap();
    let thread = crate::domain::handoff::start_writing(&old).unwrap();
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new(&thread.id, Path::new("/tmp"), "t", tx);

    view.start_handoff_wait();
    view.prompt.input.set_text("then ship");

    assert!(!view.poll_handoff() && view.prompt.input.placeholder.starts_with("handoff:"));

    crate::domain::handoff::finish(&thread.id, "# Handoff").unwrap();
    crate::domain::handoff::forget(&thread.id);

    assert!(view.poll_handoff());
    assert!(view.prompt.input.text().starts_with("# Handoff") && view.prompt.input.text().ends_with("then ship"));
    assert!(!view.prompt.input.placeholder.starts_with("handoff:"));

    let _ = std::fs::remove_dir_all(store::thread_dir(&thread.id));
    let _ = std::fs::remove_dir_all(store::thread_dir(&old.id));
}

#[test]
fn the_1st_turn_end_after_an_edit_nudges_to_the_review_once_per_install() {
    let marker = crate::engine::data_dir().join("review-hinted");
    let _ = std::fs::remove_file(&marker);
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new("hinttest-0002", Path::new("/tmp"), "t", tx);
    let now = crate::engine::now_ms();
    let at = |kind: store::Kind| store::Event {
        ts: now,
        agent: Some("nova".into()),
        kind,
    };
    let turn_end: store::Kind = serde_json::from_value(serde_json::json!({
        "kind": "turn_end", "cost": 0.0, "input": 0, "output": 0, "cache_read": 0, "cache_write": 0, "ctx": 0, "ms": 0
    }))
    .unwrap();
    let edit = store::Kind::Tool {
        id: "1".into(),
        name: "Edit".into(),
        input: serde_json::json!({"file_path": "/tmp/a.rs"}),
    };

    // a turn without an edit: 0 nudge
    hint_review(&mut view, &at(turn_end.clone()));

    assert!(view.toast.is_none());
    assert_eq!(view.panes.code.edits_ended, 0);

    hint_review(&mut view, &at(edit.clone()));
    hint_review(&mut view, &at(turn_end.clone()));

    let toast = view.toast.take().map_or_else(String::new, |(text, _)| text);

    assert!(toast.starts_with("F3: review the diff"), "{toast}");
    assert_eq!(view.panes.code.edits_ended, now, "the code tab's reload note");

    hint_review(&mut view, &at(edit));
    hint_review(&mut view, &at(turn_end));

    assert!(view.toast.is_none(), "once per install");
}
