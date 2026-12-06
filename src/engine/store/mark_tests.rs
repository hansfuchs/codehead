use super::*;
use crate::engine::store::Thread;

#[test]
fn a_shipped_mark_ends_with_the_next_agent_item() {
    let shipped = Mark {
        state: MarkState::Shipped,
        at: 100,
    };
    let open = Mark {
        state: MarkState::Open,
        at: 100,
    };

    assert!(shipped.holds(None));
    assert!(shipped.holds(Some(100)));
    assert!(!shipped.holds(Some(101)));
    assert!(open.holds(Some(101)));
}

#[test]
fn the_mark_lives_in_the_thread_record() {
    let mut thread: Thread = serde_json::from_str(r#"{"id":"t1","title":"old","dir":"/x","created":1,"updated":1}"#)
        .expect("a record without a mark");

    assert_eq!(thread.owner_choices.mark, None);

    thread.owner_choices.mark = Some(Mark {
        state: MarkState::Shipped,
        at: 7,
    });
    let json = serde_json::to_string(&thread).unwrap();
    let back: Thread = serde_json::from_str(&json).unwrap();

    assert!(json.contains(r#""mark":{"state":"shipped","at":7}"#), "{json}");
    assert_eq!(back.owner_choices.mark, thread.owner_choices.mark);
}
