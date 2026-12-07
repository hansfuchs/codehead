use super::*;

/// The file read once per content: the same stamp gives the memo's value; an atomic rewrite of
/// the same size (a new inode) and an append read again.
#[test]
fn a_file_is_read_again_only_after_a_change() {
    let dir = std::env::temp_dir().join(format!("codehead-memo-{}", std::process::id()));
    let path = dir.join("thread.json");

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&path, "aaa").unwrap();
    let memo: FileMemo<String> = FileMemo::default();
    let reads = std::cell::Cell::new(0);

    let read = || {
        memo_of_file(&memo, path.clone(), |path, _| {
            reads.set(reads.get() + 1);
            std::fs::read_to_string(path).unwrap()
        })
    };

    assert_eq!(read().as_deref(), Some("aaa"));
    assert_eq!(read().as_deref(), Some("aaa"));
    assert_eq!(reads.get(), 1);

    crate::engine::write_atomic(&path, b"bbb").unwrap();

    assert_eq!(read().as_deref(), Some("bbb"));

    std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .and_then(|mut file| file.write_all(b"c"))
        .unwrap();

    assert_eq!(read().as_deref(), Some("bbbc"));
    assert_eq!(reads.get(), 3);

    std::fs::remove_file(&path).unwrap();

    assert_eq!(read(), None);

    let _ = std::fs::remove_dir_all(&dir);
}

/// The kind of a log line from its tag, the same as its parse.
#[test]
fn the_kind_of_a_line_is_its_tag() {
    let line = serde_json::to_vec(&Event::new(
        Some("ada"),
        Kind::Text {
            text: "\"kind\":\"ask\"".into(),
        },
    ))
    .unwrap();

    assert_eq!(kind_of_line(&line), Some("text"));
    assert_eq!(kind_of_line(b"{\"ts\":1}"), None);
}
