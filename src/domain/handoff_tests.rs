use super::*;
use std::path::Path;

/// Live: `CODEHEAD_THREAD`=<id> cargo test `handoff_live` -- --ignored --nocapture
#[test]
#[ignore = "requires a live Claude harness"]
fn handoff_live() {
    let id = std::env::var("CODEHEAD_THREAD").unwrap();

    println!("{}", write(&id, "haiku").unwrap());
}

#[test]
fn tool_lines_are_short() {
    assert_eq!(
        tool_line("Edit", &serde_json::json!({"file_path": "src/x.rs", "old_string": "a"})),
        "Edit src/x.rs"
    );
    assert_eq!(
        tool_line("Bash", &serde_json::json!({"command": "cargo test\nmore"})),
        "Bash cargo test"
    );
    assert_eq!(tool_line("TodoWrite", &serde_json::json!({})), "TodoWrite");
}

#[test]
fn start_copies_the_place_and_leaves_the_draft_once() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut old = Thread::new(
        "fix deploy",
        "task",
        Path::new("/tmp"),
        vec!["ada".into(), "bob".into()],
    );

    old.branch = Some("task/fix".into());
    old.port = Some(40020);
    old.sessions.insert("ada".into(), "s1".into());
    std::fs::create_dir_all(store::thread_dir(&old.id)).unwrap();
    std::fs::write(
        crate::domain::changes::comments_path(&old.id),
        r#"[{"id":"c1","path":"a.rs","line":3,"text":"off by 1","state":"open"},{"id":"c2","path":"a.rs","line":9,"text":"done","state":"resolved"}]"#,
    )
    .unwrap();
    let thread = start_writing(&old, "haiku".into()).unwrap();

    assert!(writing(&thread.id) == Writing::Busy && take_draft(&thread.id).is_none());

    finish(&thread.id, "# Handoff\n\n## Goal\nship it").unwrap();
    forget(&thread.id);

    assert_eq!(
        (
            thread.title.as_str(),
            thread.agents.len(),
            thread.port,
            thread.branch.as_deref()
        ),
        ("fix deploy (cont.)", 2, Some(40020), Some("task/fix"))
    );
    assert!(thread.sessions.is_empty() && thread.parent.as_deref() == Some(old.id.as_str()));
    assert!(take_draft(&thread.id).unwrap().starts_with("# Handoff"));
    assert!(store::load(&thread.id).unwrap().task.starts_with("# Handoff"));
    assert!(take_draft(&thread.id).is_none(), "once");

    // the open comments go on in the new thread, the resolved ones stay behind
    let carried: Vec<String> = crate::domain::changes::read_comments(&thread.id)
        .into_iter()
        .map(|comment| comment.id)
        .collect();

    assert_eq!(carried, ["c1"]);

    // a handoff of a handoff: 1 `(cont.)`
    assert_eq!(create(&thread, "x").unwrap().title, "fix deploy (cont.)");

    let _ = std::fs::remove_dir_all(store::thread_dir(&thread.id));
    let _ = std::fs::remove_dir_all(store::thread_dir(&old.id));
}

/// Live: `HANDOFF_IDS`=<id,id> cargo test `handoff_sizes_live` -- --ignored --nocapture
#[test]
#[ignore = "requires a live Claude harness"]
fn handoff_sizes_live() {
    let ids = std::env::var("HANDOFF_IDS").unwrap();

    for id in ids.split(',') {
        let doc = write(id, "haiku").unwrap();
        let dir = std::env::var("HANDOFF_OUT").unwrap_or_else(|_| "/tmp".into());

        std::fs::write(format!("{dir}/{id}.md"), &doc).unwrap();
        println!("{id}: {} bytes, ~{} tokens", doc.len(), doc.len() / 4);
    }
}

/// The facts list each file the agents wrote once, 1st write first; reads stay out.
#[test]
fn facts_list_the_files_the_agents_wrote() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let thread = Thread::new("files", "task", Path::new("/tmp"), vec!["ada".into()]);

    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();

    for (name, path) in [
        ("Edit", "src/a.rs"),
        ("Read", "src/b.rs"),
        ("Write", "src/c.rs"),
        ("Edit", "src/a.rs"),
    ] {
        let tool = Kind::Tool {
            id: name.into(),
            name: name.into(),
            input: serde_json::json!({"file_path": path}),
        };

        store::append(&thread.id, &store::Event::new(Some("ada"), tool)).unwrap();
    }

    let text = facts(&thread);

    assert!(
        text.contains("- files the agents wrote:\n  - `src/a.rs`\n  - `src/c.rs`\n"),
        "{text}"
    );
    assert!(!text.contains("src/b.rs"));
}
