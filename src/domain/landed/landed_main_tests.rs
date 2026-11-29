use super::*;

const MINUTE: u64 = 60_000;

/// A thread on main: landed after a commit since its start, with 0 uncommitted file of its time.
#[test]
fn a_thread_on_main_lands_with_a_commit_after_its_start() {
    let (created, activity) = (100 * MINUTE, 110 * MINUTE);
    let read = |head: u64, dirty: &[u64]| MainRead {
        head,
        dirty: dirty.to_vec(),
    };

    let before_a_commit = read(90 * MINUTE, &[]).land(created, activity);
    let own_file_open = read(120 * MINUTE, &[105 * MINUTE]).land(created, activity);
    let committed = read(120 * MINUTE, &[]).land(created, activity);
    let later_file_open = read(120 * MINUTE, &[90 * MINUTE, 130 * MINUTE]).land(created, activity);

    assert_eq!(before_a_commit, Land::Main, "0 commit since its start");
    assert_eq!(own_file_open, Land::Main, "a file of its time is uncommitted");
    assert_eq!(committed, Land::Landed);
    assert_eq!(later_file_open, Land::Landed, "files changed before / after its time");
}
