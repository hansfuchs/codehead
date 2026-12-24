use serde_json::json;

use super::*;

#[test]
fn a_plain_json_answer_is_1_message() {
    let messages = messages_of(r#"{"jsonrpc":"2.0","id":1,"result":{}}"#);

    assert_eq!(messages, [json!({"jsonrpc": "2.0", "id": 1, "result": {}})]);
}

#[test]
fn a_batch_answer_is_its_messages() {
    let messages = messages_of(r#"[{"id":1},{"id":2}]"#);

    assert_eq!(messages, [json!({"id": 1}), json!({"id": 2})]);
}

#[test]
fn an_event_stream_is_1_message_per_event() {
    let body = "event: message\r\ndata: {\"method\":\"notifications/progress\"}\r\n\r\nid: 7\ndata: {\"id\":1,\ndata: \"result\":{}}\n\n: ping\n\n";

    let messages = messages_of(body);

    assert_eq!(
        messages,
        [
            json!({"method": "notifications/progress"}),
            json!({"id": 1, "result": {}})
        ]
    );
}

#[test]
fn an_empty_answer_is_0_messages() {
    let messages = messages_of("  \n");

    assert_eq!(messages, Vec::<Value>::new());
}

#[test]
fn an_unknown_server_is_refused() {
    let reply = forward("t", &json!({"op": "mcp", "server": "nope", "message": {"id": 1}}));

    assert_eq!(reply["ok"], false);
    assert!(reply["error"].as_str().unwrap().contains("nope"), "{reply}");
}

#[test]
fn a_server_of_another_space_is_refused() {
    let spaces = [crate::domain::spaces::Space {
        id: "work".into(),
        mcp: vec!["jira".into()],
        ..crate::domain::spaces::Space::default()
    }];

    assert!(in_space("jira", &spaces, Some("work")).is_ok());
    assert!(in_space("jira", &spaces, Some("personal")).is_err());
    assert!(in_space("notion", &spaces, Some("personal")).is_ok());
}
