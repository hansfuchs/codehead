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

    // $CODEHEAD_TOOLS unset: every group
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
fn groups_list_only_their_tools_and_ops_dispatch() {
    let groups = vec!["core".to_string(), "flow".to_string()];
    let listed = tools(Some(&groups));
    let names: Vec<&str> = listed
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();

    assert_eq!(names, ["send", "agents", "thread", "flow"]);
    assert!(listed[0].get("group").is_none());
    assert!(schema_bytes(&["core"]) < schema_bytes(&["core", "review"]));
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
}

#[test]
fn a_session_needs_review_flow_and_stash_only_when_the_message_asks() {
    let thread =
        crate::engine::store::Thread::new("t", "task", std::path::Path::new("/nonexistent"), vec!["ada".into()]);

    assert_eq!(needed(&thread, "ada", "fix the bug"), ["core"]);
    assert_eq!(needed(&thread, "ada", "Review the diff"), ["core", "review"]);
    assert_eq!(
        needed(&thread, "ada", "[codehead flow: chore · step 1/2: plan]\n\nplan it"),
        ["core", "review", "flow"]
    );
    assert_eq!(needed(&thread, "ada", "x [codehead stash] name it"), ["core", "stash"]);
    assert_eq!(
        needed(&thread, "ada", "put the docs in a New Thread"),
        ["core", "spawn"]
    );
    assert_eq!(
        parse(Some("core,flow")),
        Some(vec!["core".to_string(), "flow".to_string()])
    );
    assert_eq!(parse(None), None);
}

#[test]
fn a_continued_thread_or_a_named_thread_gets_thread_read() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let old = crate::engine::store::Thread::new("old", "task", std::path::Path::new("/tmp"), vec!["ada".into()]);

    old.save().unwrap();

    let mut thread = crate::engine::store::Thread::new("t", "task", std::path::Path::new("/tmp"), vec!["ada".into()]);

    assert_eq!(
        needed(&thread, "ada", "fix 0123456789abcdef"),
        ["core"],
        "0 such thread"
    );
    assert_eq!(
        needed(&thread, "ada", &format!("what did {} decide?", old.id)),
        ["core", "lineage"]
    );

    thread.parent = Some(old.id.clone());

    assert_eq!(needed(&thread, "ada", "go on"), ["core", "lineage"]);
    assert!(
        call(&thread.id, "ada", "thread_read", &json!({"question": "why?"}))
            .unwrap_err()
            .contains("no thread")
    );
}

#[test]
fn ops_that_write_records_go_to_the_host_from_a_sandbox() {
    assert!(writes_records("thread", "title"));
    assert!(writes_records("projects", "set"));
    assert!(writes_records("review", "comment"));
    assert!(writes_records("thread_create", ""));
    assert!(!writes_records("thread", "status"));
    assert!(!writes_records("review", "list"));
    assert!(!writes_records("workers", ""));
}
