use super::*;

/// A recorded tree reads back with its source; an other tree, a path: 0 stamp.
#[test]
fn a_recorded_tree_reads_back_and_a_path_never() {
    let _env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let nanos = std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap().as_nanos();
    let tree = format!("{nanos:040x}");

    record(&tree, "just check");
    record("../ledger", "just check");

    assert_eq!(source(&tree).as_deref(), Some("just check"));
    assert_eq!(source(&"f".repeat(40)), None);
    assert_eq!(source("../ledger"), None);

    let _ = std::fs::remove_file(dir().join(&tree));
}
