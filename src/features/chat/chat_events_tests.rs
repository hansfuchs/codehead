use super::*;

/// A `working` status: 0 chat row (state kept for the card); blocked / done: 1 row each.
#[test]
fn a_working_status_adds_0_chat_rows() {
    let mut thread = Thread::default();

    thread.push(&event_of(
        Some("ada"),
        Kind::Status {
            state: "working".into(),
            note: "subthread display: chat → status line".into(),
        },
    ));

    assert!(
        thread.items.is_empty() && thread.status["ada"].0 == "working",
        "{:?}",
        thread.items
    );

    thread.push(&event_of(
        Some("ada"),
        Kind::Status {
            state: "blocked".into(),
            note: "waits on @bob".into(),
        },
    ));
    thread.push(&event_of(
        Some("ada"),
        Kind::Status {
            state: "done".into(),
            note: String::new(),
        },
    ));

    assert_eq!(thread.items.len(), 2);
}

/// Sequence lines give 0 chat items: the agent card shows the step.
#[test]
fn sequence_lines_add_0_chat_items() {
    let mut thread = Thread::default();

    thread.push(&event_of(
        Some("ada"),
        Kind::Text {
            text: "plan written".into(),
        },
    ));
    thread.push(&event_of(
        Some("ada"),
        Kind::Sequence {
            op: "step".into(),
            text: "▶ refactor · step 3/8 plan approval · @ada".into(),
        },
    ));
    thread.push(&event_of(
        None,
        Kind::Sequence {
            op: "wait".into(),
            text: "owner: approve · plan approval".into(),
        },
    ));
    thread.push(&event_of(Some("ada"), Kind::Text { text: "waiting".into() }));

    assert_eq!(thread.items.len(), 2, "{:?}", thread.items);
    assert!(
        !thread
            .items
            .iter()
            .any(|it| matches!(it, Item::Note(note) if note.agent == "flow"))
    );
}

#[test]
fn the_edits_note_names_the_1st_file_and_counts_the_rest() {
    let mut thread = Thread::default();

    for summary in ["owner: src/a.rs:1-4, src/b.rs:9, src/c.rs:2", "@bob: a.rs:4"] {
        thread.push(&event_of(
            Some("ada"),
            Kind::Edits {
                summary: summary.into(),
                size: 0,
            },
        ));
    }

    let heads: Vec<&str> = thread
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Note(note) => Some(note.head.as_str()),
            _ => None,
        })
        .collect();

    assert_eq!(heads, ["read your edits: a.rs and 2 more", "read bob’s edits: a.rs"]);
}

#[test]
fn interrupted_turns_are_no_errors() {
    let mut thread = Thread::default();
    let end = |error: &str| Kind::TurnEnd {
        cost: 0.0,
        input: 0,
        output: 0,
        cache_read: 0,
        cache_write: 0,
        ctx: 0,
        window: 0,
        ms: 1,
        error: Some(error.into()),
    };

    thread.push(&event_of(Some("ada"), Kind::TurnStart));
    thread.push(&event_of(Some("ada"), end(crate::engine::host::INTERRUPTED)));

    assert!(matches!(thread.items.last(), Some(Item::Note(note)) if note.level == Level::Line));

    thread.push(&event_of(Some("ada"), Kind::TurnStart));
    thread.push(&event_of(Some("ada"), end("error_during_execution")));

    assert!(matches!(thread.items.last(), Some(Item::Note(note)) if note.level == Level::Turn));
}

/// Notes go out of the middle: a run in progress, opened and fresh rows stay the same items.
#[test]
fn removed_items_shift_every_index_after_them() {
    let mut thread = Thread::default();

    for head in ["keep", "gone", "gone", "run"] {
        thread.items.push(Item::Note(Note::line("ada", head)));
    }

    thread.open_run.insert("ada".into(), vec![1, 3]);
    thread.fresh = vec![0, 2, 3];
    thread.opened = vec![3];
    thread.logged = 4;
    thread.touched.set(4);
    thread.remove_items(|item| matches!(item, Item::Note(note) if note.head == "gone"));

    assert_eq!(thread.items.len(), 2);
    assert_eq!(thread.open_run["ada"], [1]);
    assert_eq!((thread.fresh, thread.opened, thread.logged), (vec![0, 1], vec![1], 2));
    assert_eq!(thread.touched.get(), 1, "rows from the 1st gap draw again");
}

/// The owner removes an agent that waits and works: 0 ask, 0 running call, 0 animation stays.
#[test]
fn a_removed_agent_has_nothing_open() {
    let mut thread = Thread::default();
    let tool = |id: &str, command: &str| Kind::Tool {
        id: id.into(),
        name: "Bash".into(),
        input: serde_json::json!({"command": command}),
    };

    thread.push(&event_of(Some("ada"), Kind::TurnStart));
    thread.push(&event_of(Some("ada"), tool("long", "sleep 900")));

    // others fill the chat: the call is further up than the last 64 items
    for i in 0..80 {
        thread.push(&event_of(
            Some("bob"),
            Kind::Text {
                text: format!("line {i}"),
            },
        ));
        thread.push(&event_of(Some("bob"), turn_end(Some("x"))));
    }

    thread.note_memory("ada".into(), "started", (0, 0), "");
    thread.push(&event_of(Some("ada"), Kind::Leave));

    let runs = thread
        .items
        .iter()
        .filter(|item| matches!(item, Item::Run(run) if run.running()))
        .count();

    assert_eq!(runs, 0);
    assert!(!thread.summarizing("ada"));
}
