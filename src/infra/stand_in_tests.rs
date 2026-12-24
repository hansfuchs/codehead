use super::*;

fn note(started: u64, code: Option<i32>) -> Note {
    Note {
        words: vec!["cargo".into(), "test".into()],
        dir: "/repo".into(),
        started,
        ended: started + 5,
        code,
        pid: 7,
        parent: None,
    }
}

#[test]
fn notes_come_back_from_the_time_a_call_started() {
    let dir = crate::infra::fixture::temp_dir("stand-in-notes");
    let path = dir.join("ran.jsonl");

    write_note(&path, &note(10, Some(0))).unwrap();
    write_note(&path, &note(20, Some(101))).unwrap();
    write_note(&path, &note(30, None)).unwrap();

    let notes = notes_since(&path, 15);

    assert_eq!(notes, [note(20, Some(101)), note(30, None)]);
}

#[test]
fn a_missing_file_has_no_notes() {
    assert_eq!(notes_since(Path::new("/nonexistent/ran.jsonl"), 0), []);
}

#[test]
fn a_link_in_the_place_of_the_notes_is_not_read() {
    let dir = crate::infra::fixture::temp_dir("stand-in-link");
    let path = dir.join("ran.jsonl");

    write_note(&dir.join("other.jsonl"), &note(10, None)).unwrap();
    std::os::unix::fs::symlink(dir.join("other.jsonl"), &path).unwrap();

    assert_eq!(notes_since(&path, 0), []);
}
