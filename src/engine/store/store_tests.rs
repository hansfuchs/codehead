use super::*;

#[test]
fn a_tail_from_the_end_starts_at_a_whole_line_and_the_head_holds_the_rest() {
    let thread = Thread::new("t", "do it", Path::new("/tmp"), vec!["ada".into()]);

    thread.save().unwrap();

    for i in 0..20 {
        append(
            &thread.id,
            &Event {
                ts: i,
                agent: Some("ada".into()),
                kind: Kind::Text {
                    text: format!("line {i} {}", "x".repeat(40)),
                },
            },
        )
        .unwrap();
    }

    let len = std::fs::metadata(events_path(&thread.id)).unwrap().len();
    let (mut tail, end) = Tail::from_end(&thread.id, len / 3);

    assert!(end > 0 && end < len);

    let (head, rest) = (head(&thread.id, end), tail.read());

    assert!(!head.is_empty() && !rest.is_empty());

    let ts: Vec<u64> = head.iter().chain(&rest).map(|event| event.ts).collect();

    assert_eq!(ts, (0..20).collect::<Vec<_>>(), "every event once, in order");

    // a short log: the whole of it from the tail, 0 head
    let (_, end) = Tail::from_end(&thread.id, len + 10);

    assert_eq!(end, 0);

    let _ = std::fs::remove_dir_all(thread_dir(&thread.id));
}

#[test]
fn events_round_trip_and_tail_reads_only_new_lines() {
    // the test process's data dir: 0 $CODEHEAD_HOME (a set var moves every other test's
    // threads mid-run: a stash written before it, read after it, is gone)
    let thread = Thread::new("t", "do it", Path::new("/tmp"), vec!["ada".into()]);

    thread.save().unwrap();
    let mut tail = Tail::new(&thread.id);

    append(
        &thread.id,
        &Event::new(
            None,
            Kind::Prompt {
                from: "owner".into(),
                to: vec!["ada".into()],
                text: "hi".into(),
            },
        ),
    )
    .unwrap();
    append(
        &thread.id,
        &Event::new(Some("ada"), Kind::Text { text: "hello".into() }),
    )
    .unwrap();

    assert_eq!(tail.read().len(), 2);
    assert_eq!(tail.read(), [] as [crate::engine::store::Event; 0]);

    append(&thread.id, &Event::new(Some("ada"), Kind::TurnStart)).unwrap();
    let events = tail.read();

    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, Kind::TurnStart);
    assert_eq!(load(&thread.id[..14]).unwrap().agents, vec!["ada".to_string()]);
    assert!(load("").is_none(), "an empty id is never the only thread");

    for id in ["zz-twin-1", "zz-twin-2"] {
        let mut twin = thread.clone();

        twin.id = id.into();
        twin.save().unwrap();
    }

    assert!(load("zz-twin-").is_none(), "a prefix of 2 threads names none");
    assert!(load("zz-twin-1").is_some());

    for id in ["zz-twin-1", "zz-twin-2"] {
        let _ = std::fs::remove_dir_all(thread_dir(id));
    }

    // 8 writers at once (host, views, CLI): the lock keeps each update
    let writers: Vec<_> = (0..8)
        .map(|writer| {
            let id = thread.id.clone();

            std::thread::spawn(move || {
                add_ten_agents(writer, &id);
            })
        })
        .collect();

    for handle in writers {
        handle.join().unwrap();
    }

    assert_eq!(load(&thread.id).unwrap().agents.len(), 81);

    let _ = std::fs::remove_dir_all(thread_dir(&thread.id));
}

fn add_ten_agents(writer: i32, id: &str) {
    for i in 0..10 {
        update(id, |thread| thread.agents.push(format!("a{writer}-{i}"))).unwrap();
    }
}

#[test]
fn owner_choices_keep_the_legacy_json_fields() {
    let mut thread = Thread::new("title", "task", std::path::Path::new("/tmp"), Vec::new());

    thread.owner_choices.title_set = true;
    let mut value = serde_json::to_value(&thread).unwrap();

    assert_eq!(value["title_set"], true);
    assert!(value.get("owner_choices").is_none());
    assert_eq!(serde_json::from_value::<Thread>(value.clone()).unwrap(), thread);

    // a record from before the projects' removal still loads
    value["projects"] = serde_json::json!(["bug-fixes"]);
    value["projects_set"] = serde_json::json!(true);

    assert_eq!(serde_json::from_value::<Thread>(value.clone()).unwrap(), thread);

    value.as_object_mut().unwrap().remove("title_set");
    let restored: Thread = serde_json::from_value(value).unwrap();

    assert!(!restored.owner_choices.title_set);
}

/// `> branch`: the copy keeps the parent's sandbox and access, never the settings' defaults.
/// Agents the owner let out of the parent's sandbox run in the copy's again.
#[test]
fn a_branch_keeps_the_parents_sandbox_access() {
    use crate::domain::sandbox_access::{Access, Template};

    let mut thread = Thread::new("t", "do it", Path::new("/tmp"), vec!["ada".into()]);

    thread.access = Access {
        template: Some(Template::Private),
        rules: Vec::new(),
    };
    thread.sandbox = Some("bwrap".into());
    thread.set_outside_sandbox("ada", true);
    thread.save().unwrap();

    let branch = fork(&thread.id).unwrap();

    assert_eq!(branch.access, thread.access);
    assert_eq!(branch.sandbox, thread.sandbox);
    assert!(!branch.outside_sandbox("ada"));
    assert_eq!(
        load(&branch.id).map(|loaded| loaded.access),
        Some(thread.access.clone())
    );
}

/// A move: the record points at the new repo, its worktree comes (pending, on BRANCH); the old
/// worktree stays as an added checkout, the old worktree's port block goes.
#[test]
fn relocate_points_the_thread_at_a_pending_worktree_of_the_new_repo() {
    let old = std::env::temp_dir().join(format!("codehead-relocate-{}", std::process::id()));

    std::fs::create_dir_all(&old).unwrap();
    let mut thread = Thread::new("t", "do it", Path::new("/repos/a"), vec!["ada".into()]);

    thread.worktree = Some(old.display().to_string());
    thread.branch = Some("task/old".into());
    thread.port = Some(4100);
    thread.base_commit = Some("abc".into());

    thread.relocate("/repos/b", "task/new");

    assert_eq!(
        (
            thread.dir.as_str(),
            thread.repo.as_deref(),
            thread.worktree.as_deref(),
            thread.worktree_pending.as_deref(),
            thread.branch.as_deref(),
        ),
        ("/repos/b", Some("/repos/b"), None, Some("task/new"), Some("task/new"))
    );
    assert_eq!((thread.port, thread.base_commit.as_deref()), (None, None));
    assert_eq!(
        thread.checkouts,
        [Checkout {
            dir: old.display().to_string(),
            branch: Some("task/old".into()),
        }]
    );

    std::fs::remove_dir_all(&old).unwrap();
}

/// A move from a work dir that is no worktree of the thread ($HOME, a main checkout): 0 checkout.
#[test]
fn relocate_from_a_main_checkout_adds_no_checkout() {
    let mut thread = Thread::new("t", "do it", Path::new("/repos/a"), vec!["ada".into()]);

    thread.relocate("/repos/b", "task/new");

    assert_eq!((thread.dir.as_str(), thread.checkouts.len()), ("/repos/b", 0));
}

#[test]
fn the_agents_out_of_the_sandbox_round_trip_and_follow_a_rename() {
    let thread = Thread::new("t", "do it", Path::new("/tmp"), vec!["ada".into(), "bob".into()]);
    let empty = serde_json::to_string(&thread).unwrap();

    assert!(!empty.contains("unsandboxed"), "{empty}");

    thread.save().unwrap();

    let changed = update(&thread.id, |thread| thread.set_outside_sandbox("ada", true)).unwrap();
    let loaded = load(&thread.id).unwrap();

    assert_eq!(changed.unsandboxed, ["ada"]);
    assert!(loaded.outside_sandbox("ada") && !loaded.outside_sandbox("bob"));

    let mut renamed = loaded;

    renamed.set_outside_sandbox("ada", true);
    renamed.rename_agent("ada", "eva");

    assert_eq!(renamed.unsandboxed, ["eva"]);

    renamed.set_outside_sandbox("eva", false);

    assert_eq!(renamed.unsandboxed, Vec::<String>::new());

    let _ = delete(&thread.id);
}
