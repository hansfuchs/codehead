use super::*;

/// Marks of gone threads leave the file; those of listed threads and of sub-threads (dir there, 0 card) stay.
#[test]
fn prune_keeps_the_marks_of_threads_that_are_there() {
    let sub = format!("seen-sub-{}", std::process::id());

    std::fs::create_dir_all(crate::engine::store::thread_dir(&sub)).unwrap();
    let threads = vec![crate::domain::threads::Thread {
        id: "listed".into(),
        ..Default::default()
    }];
    let mut seen: HashMap<String, u64> = [("listed", 1), ("gone", 2), (sub.as_str(), 3)]
        .into_iter()
        .map(|(id, at)| (id.to_string(), at))
        .collect();

    let pruned = prune_seen(&mut seen, &threads);

    assert_eq!(pruned, ["gone"]);
    assert_eq!(seen.len(), 2);
    assert!(seen.contains_key("listed") && seen.contains_key(&sub));
    assert!(prune_seen(&mut seen, &threads).is_empty(), "0 change: 0 write");

    let _ = std::fs::remove_dir_all(crate::engine::store::thread_dir(&sub));
}

/// Tests never write the owner's seen marks.
#[test]
fn seen_marks_of_tests_lie_in_the_temp_dir() {
    assert!(
        seen_path().starts_with(std::env::temp_dir()),
        "{}",
        seen_path().display()
    );
}

/// A plain start opens the thread seen last: never an archived one, a sub-thread or a gone one.
#[test]
fn the_newest_mark_of_an_open_main_thread_is_the_last_opened() {
    let make = |state: &str, of: Option<&str>| {
        let mut thread = crate::engine::store::Thread::new("t", "", std::path::Path::new("/"), Vec::new());

        thread.state = state.into();
        thread.of = of.map(str::to_string);
        thread.save().unwrap();
        thread.id
    };

    let older = make("open", None);
    let last = make("done", None);
    let archived = make("archived", None);
    let sub = make("open", Some(&older));
    let marks = [
        (&older, 1),
        (&last, 2),
        (&archived, 3),
        (&sub, 4),
        (&"gone".to_string(), 5),
    ];
    let seen = marks.into_iter().map(|(id, at)| (id.clone(), at)).collect();

    let found = newest_seen(seen).map(|thread| thread.id);

    assert_eq!(found, Some(last.clone()));
    assert!(newest_seen(HashMap::new()).is_none());

    for id in [older, last, archived, sub] {
        let _ = std::fs::remove_dir_all(crate::engine::store::thread_dir(&id));
    }
}

/// 2 codehead windows: each writes its own mark into the file as it is now, never its old copy of all.
#[test]
fn marks_written_at_once_all_stay() {
    let ids: Vec<String> = (0..8)
        .map(|i| format!("seen-race-{}-{i}", std::process::id()))
        .collect();

    std::thread::scope(|scope| {
        for id in &ids {
            scope.spawn(|| mark_seen_now(id));
        }
    });

    let seen = read_seen();

    assert!(ids.iter().all(|id| seen.contains_key(id)), "{seen:?}");
}

/// The 64 KB tail of a log starts inside a character: the last item is still found.
#[test]
fn the_last_item_is_found_when_the_tail_starts_inside_a_character() {
    let path = crate::infra::fixture::temp_dir("card-tail").join("events.jsonl");
    let last = serde_json::to_string(&crate::engine::store::Event {
        ts: 7,
        agent: None,
        kind: crate::engine::store::Kind::Text { text: "done".into() },
    })
    .unwrap();

    let found = [0, 1].map(|shift| {
        std::fs::write(&path, format!("{}{}\n{last}\n", "x".repeat(shift), "ü".repeat(40_000))).unwrap();
        read_last_item(&path, std::fs::metadata(&path).unwrap().len())
    });

    assert_eq!(found, [Some(7), Some(7)]);
}
