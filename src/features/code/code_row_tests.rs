use std::time::Duration;

use super::*;
use crate::features::code::turns::{Owner, Who};

const CLEAN: Owner = Owner {
    unsaved: Some(false),
    here: false,
};

fn who(agent: &str) -> Who {
    Who {
        thread: agent.into(),
        agent: agent.into(),
    }
}

fn root() -> &'static Path {
    Path::new("/repo")
}

fn text(locks: &Locks, live: Live, now: Instant) -> String {
    words(locks, root(), live, now).map_or_else(String::new, |words| {
        format!("{} {} | {}", words.agent, words.text, words.hint)
    })
}

#[test]
fn the_row_follows_a_turn_from_its_1st_edit_to_its_end() {
    let mut locks = Locks::new();
    let now = Instant::now();
    let (kira, file) = (who("KIRA"), root().join("a.rs"));

    locks.started(kira.clone(), root(), now);
    let reads = (text(&locks, Live::Off, now), text(&locks, Live::Waits, now));

    locks.claim(&kira, root(), &file, CLEAN, now).unwrap();
    locks.snapshot(&kira, &file, "one\n".into(), now);
    locks.edited(&kira, root(), &file, "one\ntwo\n".into(), now);
    let writes = text(&locks, Live::Off, now);

    locks.runs(&kira, "cargo test".into(), now);
    let later = now + Duration::from_secs(4);

    locks.tick(later);
    let runs = text(&locks, Live::Shows, later);

    locks.ended(&kira, later);
    let done = text(&locks, Live::Off, later);

    assert_eq!(reads.0, "", "0 file of hers: 0 row");
    assert!(
        reads
            .1
            .starts_with("KIRA reads · its edits will show here | type: stay here"),
        "{}",
        reads.1
    );
    assert!(
        writes.starts_with("KIRA writes a.rs · +1 −0 so far | alt+w: watch"),
        "{writes}"
    );
    assert!(
        runs.starts_with("KIRA runs cargo test · files open | esc: stop"),
        "{runs}"
    );
    assert!(done.starts_with("KIRA is done · 1 file +1 −0 | "), "{done}");
}

#[test]
fn who_waits_for_the_owner_comes_first() {
    let mut locks = Locks::new();
    let now = Instant::now();
    let (kira, dna) = (who("KIRA"), who("DNA"));
    let unsaved = Owner {
        unsaved: Some(true),
        here: true,
    };

    locks.claim(&kira, root(), &root().join("a.rs"), CLEAN, now).unwrap();
    locks
        .claim(&dna, root(), &root().join("b.rs"), unsaved, now)
        .unwrap_err();

    assert_eq!(
        text(&locks, Live::Off, now),
        "DNA needs b.rs · it has unsaved edits · +1 | ctrl+enter: save, go on"
    );
}

#[test]
fn agents_that_are_all_done_share_the_row() {
    let mut locks = Locks::new();
    let now = Instant::now();

    for (agent, file) in [("KIRA", "a.rs"), ("DNA", "b.rs"), ("AMON", "c.rs")] {
        let (who, file) = (who(agent), root().join(file));

        locks.claim(&who, root(), &file, CLEAN, now).unwrap();
        locks.edited(&who, root(), &file, "one\n".into(), now);
        locks.ended(&who, now);
    }

    assert!(text(&locks, Live::Off, now).contains("and 2 more are done · 3 files"));
}
