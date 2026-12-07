use super::*;

/// Seen marks of gone threads (a test's, a deleted one) leave the file; a listed thread's and a
/// sub-thread's (its dir there, 0 card) stay.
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

    assert!(pruned);
    assert_eq!(seen.len(), 2);
    assert!(seen.contains_key("listed") && seen.contains_key(&sub));
    assert!(!prune_seen(&mut seen, &threads), "0 change: 0 write");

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
