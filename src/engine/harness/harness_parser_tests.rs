use serde_json::json;

use super::super::{Kind, Out, Parser};
use super::window_of;

fn turn_end(out: &[Out]) -> (f64, Option<String>, u64) {
    out.iter()
        .find_map(|out| match out {
            Out::Event(Kind::TurnEnd {
                cost, error, window, ..
            }) => Some((*cost, error.clone(), *window)),
            _ => None,
        })
        .expect("a turn end")
}

/// Claude Code's `total_cost_usd` is a running total of the process: each turn costs the
/// difference; a new process (a smaller total) starts over.
#[test]
fn a_turn_costs_the_difference_of_the_running_total() {
    let mut parser = Parser::default();

    let first = parser.line(&json!({"type": "result", "total_cost_usd": 0.5, "usage": {}}));
    let second = parser.line(&json!({"type": "result", "total_cost_usd": 0.75, "usage": {}}));
    let restarted = parser.line(&json!({"type": "result", "total_cost_usd": 0.25, "usage": {}}));

    assert!((turn_end(&first).0 - 0.5).abs() < 1e-9);
    assert!((turn_end(&second).0 - 0.25).abs() < 1e-9);
    assert!((turn_end(&restarted).0 - 0.25).abs() < 1e-9);
}

#[test]
fn an_error_result_carries_its_text_else_its_subtype() {
    let mut parser = Parser::default();

    let flagged = parser.line(&json!({"type": "result", "is_error": true, "result": "overloaded", "usage": {}}));
    let subtype = parser.line(&json!({"type": "result", "subtype": "error_max_turns", "usage": {}}));
    let fine = parser.line(&json!({"type": "result", "subtype": "success", "result": "done", "usage": {}}));

    assert_eq!(turn_end(&flagged).1.as_deref(), Some("overloaded"));
    assert_eq!(turn_end(&subtype).1.as_deref(), Some("error_max_turns"));
    assert_eq!(turn_end(&fine).1, None);
}

/// The window: the session model's entry, else the largest (a subagent's model adds 1).
#[test]
fn the_window_is_the_session_models_else_the_largest() {
    let usage = json!({"opus": {"contextWindow": 1_000_000}, "haiku": {"contextWindow": 200_000}});

    assert_eq!(window_of(&usage, "haiku"), 200_000);
    assert_eq!(window_of(&usage, "other"), 1_000_000);
    assert_eq!(window_of(&json!({}), "opus"), 0);
}

/// 1 message streamed in parts: its usage counts once (the last part's numbers), the turn sums
/// its model calls.
#[test]
fn a_message_in_parts_counts_once_in_the_turn() {
    let mut parser = Parser::default();

    let part = |output: u64| {
        json!({"type": "assistant", "parent_tool_use_id": null, "message": {"id": "m1", "content": [],
            "usage": {"input_tokens": 10, "output_tokens": output, "cache_read_input_tokens": 100}}})
    };

    parser.line(&part(5));
    parser.line(&part(9));
    parser.line(
        &json!({"type": "assistant", "parent_tool_use_id": null, "message": {"id": "m2", "content": [],
        "usage": {"input_tokens": 1, "output_tokens": 2, "cache_read_input_tokens": 200}}}),
    );

    let turn = parser.turn_use();

    assert_eq!((turn.input, turn.output, turn.cache_read), (11, 11, 300));
    assert_eq!(turn.ctx, 201);
}

/// Chunks of the main agent show live; a subagent's chunk and an empty one: 0.
#[test]
fn only_the_main_agents_text_chunks_stream() {
    let mut parser = Parser::default();

    let chunk = |text: &str, parent: serde_json::Value| {
        json!({"type": "stream_event", "parent_tool_use_id": parent,
            "event": {"type": "content_block_delta", "delta": {"type": "text_delta", "text": text}}})
    };

    let main = parser.line(&chunk("Hel", json!(null)));
    let sub = parser.line(&chunk("lo", json!("toolu_1")));
    let empty = parser.line(&chunk("", json!(null)));

    assert!(matches!(main.as_slice(), [Out::Delta(text)] if text == "Hel"));
    assert!(sub.is_empty() && empty.is_empty());
}

#[test]
fn rate_limits_and_compaction_become_their_events() {
    let mut parser = Parser::default();

    let limits = parser.line(
        &json!({"type": "rate_limit_event", "rate_limit_info": {"unifiedWindows":
        {"5h": {"utilization": 0.42, "resetsAt": 1_800_000_000}}}}),
    );
    let compact = parser.line(&json!({"type": "system", "subtype": "compact_boundary",
        "compact_metadata": {"pre_tokens": 150_000, "post_tokens": 12_000}}));

    assert!(
        matches!(&limits[..], [Out::Limits(windows)] if windows[0].0 == "5h" && (windows[0].1 - 42.0).abs() < 1e-9)
    );
    assert!(matches!(
        &compact[..],
        [Out::Event(Kind::Compact {
            before: 150_000,
            after: 12_000,
            ..
        })]
    ));
}

/// Any line Claude Code could print, also one of the wrong shape (a string for an object, a
/// huge number): events or none, 0 panic.
#[test]
fn any_stream_json_line_parses_without_a_panic() {
    let mut parser = Parser::default();
    let mut state: u64 = 0x2545_F491_4F6C_DD1D;

    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };

    for _ in 0..20_000 {
        let _ = parser.line(&random_json(&mut next, 4));
    }
}

/// A JSON value with the keys and words of stream-json, DEPTH levels at most.
fn random_json(next: &mut impl FnMut() -> u64, depth: u32) -> serde_json::Value {
    const KEYS: [&str; 12] = [
        "type",
        "subtype",
        "message",
        "content",
        "usage",
        "result",
        "is_error",
        "text",
        "input_tokens",
        "modelUsage",
        "compact_metadata",
        "tool_use_id",
    ];

    const WORDS: [&str; 8] = [
        "result",
        "assistant",
        "system",
        "user",
        "compact_boundary",
        "error",
        "text",
        "tool_use",
    ];

    match next() % if depth == 0 { 4 } else { 6 } {
        0 => json!(null),
        1 => json!(WORDS[(next() as usize) % WORDS.len()]),
        2 => json!((next() as i64) >> (next() % 64)),
        3 => json!(f64::from_bits(next()).is_finite()),
        4 => serde_json::Value::Array((0..next() % 4).map(|_| random_json(next, depth - 1)).collect()),
        _ => serde_json::Value::Object(
            (0..next() % 6)
                .map(|_| {
                    (
                        KEYS[(next() as usize) % KEYS.len()].to_string(),
                        random_json(next, depth - 1),
                    )
                })
                .collect(),
        ),
    }
}
