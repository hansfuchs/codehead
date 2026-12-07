use std::path::Path;

use super::*;

const NOW: u64 = 100 * YOUNG_MS;

fn thread(id: &str, of: Option<&str>, kids: &[&str], state: &str) -> store::Thread {
    let mut thread = store::Thread::new(id, "task", Path::new("/nowhere"), vec!["ada".into()]);

    thread.id = format!("orphan-test-{id}");
    thread.of = of.map(|parent| format!("orphan-test-{parent}"));
    thread.kids = kids.iter().map(|kid| format!("orphan-test-{kid}")).collect();
    thread.state = state.into();
    thread.created = NOW - 2 * YOUNG_MS;

    thread
}

/// A sub-thread its parent lists: kept. Parent gone, archived, or 0 listed: an orphan. A young
/// sub-thread (its start): kept.
#[test]
fn orphans_are_sub_threads_0_parent_watches() {
    let mut young = thread("young", Some("gone"), &[], "open");

    young.created = NOW - 1;

    let threads = vec![
        thread("parent", None, &["listed"], "open"),
        thread("listed", Some("parent"), &[], "open"),
        thread("unlisted", Some("parent"), &[], "open"),
        thread("old", None, &["below-archived"], "archived"),
        thread("below-archived", Some("old"), &[], "open"),
        thread("below-gone", Some("gone"), &[], "open"),
        young,
    ];

    let mut found = orphans(&threads, NOW);

    found.sort();

    assert_eq!(
        found,
        vec![
            "orphan-test-below-archived".to_string(),
            "orphan-test-below-gone".into(),
            "orphan-test-unlisted".into()
        ]
    );
}
