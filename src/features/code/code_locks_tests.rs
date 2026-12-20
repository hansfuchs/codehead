use super::*;

const CLEAN: Owner = Owner {
    unsaved: Some(false),
    here: false,
};
const HERE: Owner = Owner {
    unsaved: Some(false),
    here: true,
};
const UNSAVED: Owner = Owner {
    unsaved: Some(true),
    here: true,
};

fn who(agent: &str) -> Who {
    Who {
        thread: "t".into(),
        agent: agent.into(),
    }
}

fn file() -> &'static Path {
    Path::new("/repo/a.rs")
}

fn dir() -> &'static Path {
    Path::new("/repo")
}

fn seconds(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

/// KIRA holds `a.rs` since `now`.
fn locked() -> (Locks, Instant) {
    let mut locks = Locks::new();
    let now = Instant::now();

    assert_eq!(locks.claim(&who("KIRA"), dir(), file(), CLEAN, now), Ok(()));
    (locks, now)
}

#[test]
fn a_file_stays_locked_until_it_is_done_and_settled() {
    let (mut locks, now) = locked();

    locks.edited(&who("KIRA"), dir(), file(), "one\n".into(), now);
    locks.done(&who("KIRA"), file(), now + seconds(5));
    locks.tick(now + seconds(5));
    let settling = !locks.locked_in(file()).is_empty();

    locks.tick(now + seconds(5) + Duration::from_millis(400));

    assert!(settling);
    assert_eq!(locks.locked_in(file()).len(), 0);
}

#[test]
fn a_long_run_opens_every_file_and_they_stay_open() {
    let (mut locks, now) = locked();
    let kira = who("KIRA");

    locks.runs(&kira, "cargo test".into(), now + seconds(1));
    locks.tick(now + seconds(3));
    let short = !locks.locked_in(file()).is_empty();

    locks.tick(now + seconds(4));
    let long = !locks.locked_in(file()).is_empty();
    let told = locks.turns[0].runs(now + seconds(4)).map(str::to_string);

    locks.ran(&kira, now + seconds(600));
    locks.tick(now + seconds(600));

    assert!(short && !long);
    assert_eq!(told.as_deref(), Some("cargo test"));
    assert_eq!(locks.locked_in(file()).len(), 0);
}

#[test]
fn a_hung_agent_loses_its_files_after_30_seconds() {
    let (mut locks, now) = locked();

    locks.tick(now + seconds(29));
    let held = !locks.locked_in(file()).is_empty();

    locks.tick(now + seconds(30));

    assert!(held && locks.locked_in(file()).is_empty());
}

#[test]
fn no_file_is_locked_for_more_than_2_minutes_of_a_turn() {
    let (mut locks, now) = locked();
    let kira = who("KIRA");

    for at in (0..240).step_by(10) {
        locks.edited(&kira, dir(), file(), format!("{at}\n"), now + seconds(at));
        locks.tick(now + seconds(at));
        let _ = locks.claim(&kira, dir(), file(), CLEAN, now + seconds(at));

        assert_eq!(!locks.locked_in(file()).is_empty(), at < 120, "{at} s");
    }

    locks.grant(&kira, file(), now + seconds(240));
    let again = locks.claim(&kira, dir(), file(), CLEAN, now + seconds(240));

    assert_eq!(again, Ok(()));
}

#[test]
fn the_owners_file_is_asked_for_once_after_a_pause() {
    let mut locks = Locks::new();
    let kira = who("KIRA");
    let now = Instant::now();

    locks.pressed(dir(), now);
    let unsaved = locks.claim(&kira, dir(), file(), UNSAVED, now);
    let typing = locks.question(dir(), now + seconds(1)).is_some();

    locks.waits(&kira, file(), now + seconds(2));
    let paused = locks.question(dir(), now + seconds(2)).is_some();

    locks.pressed(dir(), now + seconds(3));
    let _ = locks.claim(&kira, dir(), file(), HERE, now + seconds(6));
    let again = locks.question(dir(), now + seconds(6)).is_some();

    locks.grant(&kira, file(), now + seconds(7));
    let granted = locks.claim(&kira, dir(), file(), HERE, now + seconds(7));

    assert_eq!(unsaved, Err(Why::Unsaved));
    assert!(!typing && paused && !again);
    assert_eq!(granted, Ok(()));
}

#[test]
fn no_answer_counts_as_unsaved_edits() {
    let mut locks = Locks::new();
    let claimed = locks.claim(&who("KIRA"), dir(), file(), Owner::default(), Instant::now());

    assert_eq!(claimed, Err(Why::Busy));
    assert_eq!(locks.locked_in(file()).len(), 0);
}

#[test]
fn a_file_of_2_agents_opens_once_both_are_done() {
    let (mut locks, now) = locked();

    let _ = locks.claim(&who("DNA"), dir(), file(), CLEAN, now);

    locks.ended(&who("KIRA"), now);
    let other = locks.has(&who("DNA"), file(), now);

    locks.ended(&who("DNA"), now);

    assert!(other);
    assert_eq!(locks.locked_in(file()).len(), 0);
}

#[test]
fn the_file_the_work_came_from_is_free_until_the_owner_changes_it() {
    let mut locks = Locks::new();
    let kira = who("KIRA");
    let now = Instant::now();

    locks.hand_over(file());
    let free = locks.claim(&kira, dir(), file(), HERE, now);

    locks.ended(&kira, now);
    let changed = locks.claim(&kira, dir(), file(), UNSAVED, now);
    let saved = locks.claim(&kira, dir(), file(), HERE, now);

    assert_eq!(free, Ok(()));
    assert_eq!(changed, Err(Why::Unsaved));
    assert_eq!(saved, Err(Why::Here));
}

#[test]
fn an_ask_nobody_repeats_ends_and_the_turn_says_what_it_missed() {
    let mut locks = Locks::new();
    let kira = who("KIRA");
    let now = Instant::now();

    let _ = locks.claim(&kira, dir(), file(), HERE, now);

    locks.tick(now + seconds(3));
    let asks = locks.ask(dir()).is_some();

    locks.ended(&kira, now + seconds(4));

    assert!(!asks);
    assert_eq!(locks.turns[0].missed(), Some(file()));
}

#[test]
fn a_newer_edit_is_read_again_even_if_the_last_read_failed() {
    let (mut locks, now) = locked();

    locks.edited(&who("KIRA"), dir(), file(), "one\n".into(), now);
    let first = locks.due(now, |_| true);
    let soon = locks.due(now + Duration::from_millis(500), |_| true);
    let again = locks.due(now + seconds(1), |_| true);

    locks.edited(&who("KIRA"), dir(), file(), "two\n".into(), now + seconds(3));
    locks.fresh(&again[0]);
    let newer = locks.due(now + seconds(3), |_| true);

    locks.fresh(&newer[0]);

    assert_eq!((first.len(), soon.len(), newer.len()), (1, 0, 1));
    assert_eq!(locks.stale_in(dir()).len(), 0);
}

/// A key during an agent's turn counts for `> undo`, one before or after it does not.
#[test]
fn a_key_in_the_turn_is_remembered_until_the_next_one() {
    let mut locks = Locks::new();
    let kira = who("KIRA");
    let now = Instant::now();

    locks.pressed(dir(), now);
    locks.started(kira.clone(), dir(), now);
    let before = locks.typed_beside(&kira);

    locks.pressed(dir(), now);
    locks.ended(&kira, now);
    let during = locks.typed_beside(&kira);

    locks.started(kira.clone(), dir(), now);
    locks.ended(&kira, now);
    locks.pressed(dir(), now);
    let after = locks.typed_beside(&kira);

    assert!(!before && during && !after);
}

#[test]
fn a_file_claimed_beside_a_long_run_stays_locked_for_its_edit() {
    let (mut locks, now) = locked();
    let kira = who("KIRA");

    locks.runs(&kira, "cargo test".into(), now);
    locks.tick(now + seconds(5));
    let opened = locks.locked_in(file()).is_empty();

    locks
        .claim(&kira, dir(), file(), CLEAN, now + seconds(6))
        .expect("a free file");
    locks.tick(now + seconds(7));
    let held = !locks.locked_in(file()).is_empty();

    locks.tick(now + seconds(9));

    assert!(opened && held);
    assert_eq!(locks.locked_in(file()).len(), 0);
}
