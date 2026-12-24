use super::*;
use crate::domain::landed::PrSeen;

fn seen(label: &str, state: gh::State) -> PrSeen {
    PrSeen {
        label: label.into(),
        state,
        head: "feature".into(),
        head_oid: "abc".into(),
    }
}

#[test]
fn a_merged_pr_is_never_read_again_a_closed_one_rarely() {
    let last = [seen("b#1", gh::State::Merged), seen("b#2", gh::State::Closed)];
    let pr = |number: u64| gh::PrRef::new("a/b", number);

    let reads = |pass: u64| [1, 2, 3].map(|number| due(&last, &pr(number), pass));

    assert_eq!(reads(0), [false, true, true]);
    assert_eq!(reads(3), [false, false, true]);
    assert_eq!(reads(CLOSED_EVERY), [false, true, true]);
}

/// A merged PR is never read again: a pass carries its open conditions, never its merged note (`pr_pass` adds it).
#[test]
fn a_pr_not_read_keeps_its_own_notes_but_not_the_merged_one() {
    let thread = store::Thread::new("carry", "task", std::path::Path::new("/tmp"), Vec::new());

    let note = |text: &str| Note {
        thread: thread.id.clone(),
        title: thread.title.clone(),
        dir: thread.work_dir(),
        kind: Kind::Conflict,
        agents: Vec::new(),
        ts: 1,
        text: text.into(),
        comment: String::new(),
    };
    let old = [
        note("b#6: merge conflict with main"),
        note("b#6 merged: archive the thread?"),
        note("b#61: merge conflict with main"),
    ];
    let cache = Cache {
        logs: HashMap::new(),
        prs: HashMap::new(),
        first: HashMap::new(),
        replies: HashMap::new(),
        system: Vec::new(),
    };
    let mut snapshot = PullRequestNotes {
        notes: Vec::new(),
        states: Vec::new(),
        seen: Vec::new(),
    };

    keep_unread(
        &cache,
        &mut HashSet::new(),
        &mut snapshot,
        (&thread, &gh::PrRef::new("a/b", 6), &old),
    );

    let texts: Vec<&str> = snapshot.notes.iter().map(|note| note.text.as_str()).collect();

    assert_eq!(texts, ["b#6: merge conflict with main"]);
}

/// A rename writes 0 log line: the notes still show the new title.
#[test]
fn a_note_shows_the_threads_title_of_now() {
    let mut thread = store::Thread::new("before", "task", std::path::Path::new("/tmp"), vec!["ada".into()]);

    thread.save().unwrap();
    let error = store::Kind::Error { message: "no".into() };

    store::append(&thread.id, &store::Event::new(Some("ada"), error)).unwrap();

    let mut cache = Cache {
        logs: HashMap::new(),
        prs: HashMap::new(),
        first: HashMap::new(),
        replies: HashMap::new(),
        system: Vec::new(),
    };

    read_thread(&thread, &mut cache);
    thread.title = "after".into();
    let titles: Vec<String> = notes_of(&thread, &cache).into_iter().map(|note| note.title).collect();

    assert_eq!(titles, ["after"]);
}
