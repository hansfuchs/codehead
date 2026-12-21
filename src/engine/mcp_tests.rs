use super::*;

#[test]
fn initialize_and_list() {
    let initialized = handle(
        "t",
        "a",
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}}),
    )
    .unwrap();

    assert_eq!(initialized["result"]["protocolVersion"], "2025-03-26");

    let listed = handle("t", "a", &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})).unwrap();

    assert_eq!(listed["result"]["tools"].as_array().unwrap().len(), 11);
    assert!(
        handle(
            "t",
            "a",
            &json!({"jsonrpc": "2.0", "method": "notifications/initialized"})
        )
        .is_none()
    );
}

#[test]
fn review_reply_adds_a_reply_and_lists_it() {
    let thread = format!("mcp-reply-{}", std::process::id());
    let _ = std::fs::remove_dir_all(super::super::store::thread_dir(&thread));

    call(
        &thread,
        "REV",
        "review",
        &json!({"op": "comment", "comments": [{"file": "a.rs", "line": 3, "severity": "low", "text": "nit"}]}),
    )
    .unwrap();

    assert_eq!(
        call(
            &thread,
            "REV",
            "review",
            &json!({"op": "reply", "id": "c1", "text": "fixed in a.rs:4"})
        )
        .unwrap(),
        "reply added to c1"
    );
    assert!(
        call(
            &thread,
            "REV",
            "review",
            &json!({"op": "reply", "id": "c9", "text": "x"})
        )
        .unwrap_err()
        .contains("c9")
    );

    let rows: Value =
        serde_json::from_str(&call(&thread, "LEAD", "review", &json!({"op": "list", "state": "open"})).unwrap())
            .unwrap();

    assert_eq!(
        (
            rows[0]["replies"][0]["author"].as_str(),
            rows[0]["replies"][0]["text"].as_str(),
            rows[0]["last_by"].as_str()
        ),
        (Some("REV"), Some("fixed in a.rs:4"), Some("REV"))
    );

    let _ = std::fs::remove_dir_all(super::super::store::thread_dir(&thread));
}

#[test]
fn every_tool_is_listed_and_ops_dispatch() {
    let listed = tools();
    let names: Vec<&str> = listed
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();

    assert_eq!(&names[..3], ["send", "agents", "thread"]);
    assert!(schema_bytes() > 1000);
    assert!(
        call("t", "a", "thread", &json!({"op": "fly"}))
            .unwrap_err()
            .contains("unknown op `fly`")
    );
    assert!(
        call("t", "a", "comment", &json!({}))
            .unwrap_err()
            .contains("unknown tool")
    );
    assert!(
        call("no-such-thread", "ada", "thread_read", &json!({"question": "why?"}))
            .unwrap_err()
            .contains("no thread")
    );

    // `flow`: the tool's old name still reaches the host (here: 0 host, so a send error)
    for tool in ["sequence", "flow"] {
        let error = call("no-such-thread", "ada", tool, &json!({"op": "step"})).unwrap_err();

        assert!(!error.contains("unknown"), "{tool}: {error}");
    }
}

#[test]
fn ops_that_write_records_go_to_the_host_from_a_sandbox() {
    assert!(writes_records("thread", "title"));
    assert!(writes_records("review", "comment"));
    assert!(writes_records("thread_create", ""));
    assert!(!writes_records("thread", "status"));
    assert!(!writes_records("review", "list"));
    assert!(!writes_records("workers", ""));
}

/// A review comment whose quote is not at its line goes; one without a quote stays.
#[test]
fn review_comments_with_a_false_quote_are_dropped() {
    let root = crate::infra::fixture::temp_dir("review-quotes");

    std::fs::write(root.join("lib.rs"), "fn a() {}\nfn b() { panic!() }\n").unwrap();
    let comments = json!([
        {"file": "lib.rs", "line": 2, "severity": "high", "text": "panics", "quote": "fn b() { panic!() }"},
        {"file": "lib.rs", "line": 2, "severity": "high", "text": "unwraps", "quote": "x.unwrap()"},
        {"file": "lib.rs", "line": 1, "severity": "low", "text": "empty fn"},
    ]);

    let (kept, dropped) = super::quoted_comments(Some(&root), &comments);

    assert_eq!(kept.as_array().map(Vec::len), Some(2));
    assert_eq!(dropped, vec!["lib.rs:2".to_string()]);

    let _ = std::fs::remove_dir_all(&root);
}
