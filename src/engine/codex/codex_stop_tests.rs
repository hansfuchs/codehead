use super::super::harness::Driver;
use super::tests::{events, sent, test_state};
use super::{Arc, Conn, Kind, Mutex, Out, Pending, json};

fn stop(conn: &Conn) {
    conn.clone().interrupt().unwrap();
}

/// A stop while the thread is still made: the messages are dropped and their turn ends.
#[test]
fn a_stop_before_the_first_turn_ends_it() {
    let (mut state, lines, rx) = test_state();

    state.queue.push_back("hi".into());
    let conn = Conn(Arc::new(Mutex::new(state)));

    stop(&conn);

    assert_eq!(sent(&lines), Vec::<super::Value>::new());
    assert!(matches!(
        &events(&rx)[..],
        [Out::Event(Kind::TurnEnd { error: Some(_), .. })]
    ));
}

/// A stop between `turn/start` and its answer goes out once the turn has its id.
#[test]
fn a_stop_waits_for_the_turns_id() {
    let (mut state, lines, _rx) = test_state();

    state.thread = Some("t1".into());
    state.queue.push_back("hi".into());
    state.pump().unwrap();
    let conn = Conn(Arc::new(Mutex::new(state)));

    stop(&conn);

    assert_eq!(sent(&lines).len(), 1);

    let turn = json!({"turn": {"id": "u1"}});
    let mut state = conn.0.lock().unwrap();

    state.incoming(&json!({"id": 1, "result": turn})).unwrap();
    state
        .incoming(&json!({"method": "turn/started", "params": turn}))
        .unwrap();
    let stops = sent(&lines);

    assert_eq!(stops.len(), 1);
    assert_eq!(stops[0]["method"], "turn/interrupt");
    assert_eq!(stops[0]["params"], json!({"threadId": "t1", "turnId": "u1"}));
}

/// The first turn of a resumed thread counts its own tokens, not the thread's past.
#[test]
fn a_resumed_thread_counts_only_its_own_turn() {
    let (mut state, _lines, rx) = test_state();

    state.queue.push_back("hi".into());
    state
        .reply(Pending::Resume, &json!({"result": {"thread": {"id": "t1"}}}))
        .unwrap();
    events(&rx);

    for total in [1_100, 1_300] {
        let usage = json!({"total": {"inputTokens": total}, "last": {"inputTokens": 100}});

        state
            .incoming(&json!({"method": "thread/tokenUsage/updated", "params": {"tokenUsage": usage}}))
            .unwrap();
    }

    let counted: Vec<u64> = events(&rx)
        .into_iter()
        .filter_map(|out| match out {
            Out::Usage(tokens) => Some(tokens.input),
            _ => None,
        })
        .collect();

    assert_eq!(counted, [100, 300]);
}
