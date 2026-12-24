use std::os::unix::fs::symlink;

use super::*;

/// A symlink to a secret reads as 0 bytes; a regular file reads.
#[test]
fn a_symlinked_file_is_never_read() {
    let root = crate::infra::fixture::temp_dir("agent-files-read");
    let secret = crate::infra::fixture::temp_dir("agent-files-secret").join("key");

    std::fs::write(&secret, "SECRET").unwrap();
    std::fs::write(root.join("a_test.rs"), "ok").unwrap();
    symlink(&secret, root.join("x_test.rs")).unwrap();

    assert_eq!(read_regular(&root, "a_test.rs").as_deref(), Some(b"ok".as_slice()));
    assert_eq!(read_regular(&root, "x_test.rs"), None);
    assert_eq!(read_regular(&root, "../a_test.rs"), None);
    assert_eq!(read_regular(&root, "/etc/passwd"), None);
}

/// A dir symlink inside the root never carries a write outside; a file symlink is replaced.
#[test]
fn a_write_never_leaves_the_root() {
    let root = crate::infra::fixture::temp_dir("agent-files-write");
    let outside = crate::infra::fixture::temp_dir("agent-files-outside");

    symlink(&outside, root.join("tests")).unwrap();
    symlink(outside.join("target"), root.join("b_test.rs")).unwrap();

    let through_dir = write_inside(&root, "tests/a_test.rs", b"x");
    let over_link = write_inside(&root, "b_test.rs", b"y");

    assert!(through_dir.is_err());
    assert!(!outside.join("a_test.rs").exists());
    assert!(over_link.is_ok());
    assert!(!outside.join("target").exists());
    assert_eq!(std::fs::read(root.join("b_test.rs")).unwrap(), b"y");
    assert!(remove_inside(&root, "tests/a_test.rs").is_err());
}

/// A FIFO never hangs the read; a big file reads only up to the cap.
#[test]
fn a_fifo_reads_as_none_and_a_big_file_stops_at_the_cap() {
    let root = crate::infra::fixture::temp_dir("agent-files-fifo");
    let fifo = std::ffi::CString::new(root.join("skips").as_os_str().as_encoded_bytes()).unwrap();

    // SAFETY: mkfifo(3) of a NUL-terminated path.
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);

    std::fs::write(root.join("big"), vec![b'x'; 4096]).unwrap();

    let piped = read_regular(&root, "skips");
    let capped = read_capped(&root, "big", 100);

    assert_eq!(piped, None);
    assert_eq!(capped.map(|bytes| bytes.len()), Some(100));
}

/// A dir symlink in the middle of the path never reads through.
#[test]
fn a_symlinked_parent_is_never_read_through() {
    let root = crate::infra::fixture::temp_dir("agent-files-parent");
    let outside = crate::infra::fixture::temp_dir("agent-files-parent-outside");

    std::fs::write(outside.join("key"), "SECRET").unwrap();
    symlink(&outside, root.join("dir")).unwrap();

    let read = read_regular(&root, "dir/key");

    assert_eq!(read, None);
}

/// 2000 generated paths: `..`, an absolute part or a linked parent dir is None; any other stays below ROOT.
#[test]
fn generated_paths_never_leave_the_root() {
    const PARTS: [&str; 9] = ["a", "b", "..", ".", "", "link", "x y", "ü", "/"];

    let root = crate::infra::fixture::temp_dir("agent-files-generated");
    let outside = crate::infra::fixture::temp_dir("agent-files-generated-outside");
    let mut random = crate::infra::fixture::Random::default();

    std::fs::create_dir_all(root.join("a").join("b")).unwrap();
    symlink(&outside, root.join("link")).unwrap();

    for _ in 0..2000 {
        let count = 1 + random.below(4);
        let parts: Vec<&str> = (0..count).map(|_| random.pick(&PARTS)).collect();
        let rel = parts.join("/");
        let named = Path::new(&rel);
        let words = named.components().all(|part| matches!(part, Component::Normal(_)));

        // only ROOT/link is a link: a deeper `link` part names a missing dir
        let linked = named.components().count() > 1 && named.starts_with("link");

        let found = inside(&root, &rel);

        if rel.is_empty() || !words || linked {
            assert_eq!(found, None, "{rel:?}");

            continue;
        }

        assert_eq!(found, Some(root.join(&rel)), "{rel:?}");
    }
}

/// A linked index copies 0 bytes, a link at the target is never written through, a regular file keeps its mtime.
#[test]
fn copy_out_follows_0_links_on_either_side() {
    let git_dir = crate::infra::fixture::temp_dir("agent-files-copy-out");
    let hidden = crate::infra::fixture::temp_dir("agent-files-copy-out-hidden");
    let owner_file = hidden.join("owner");
    let modified = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);

    std::fs::write(hidden.join("key"), "SECRET").unwrap();
    std::fs::write(&owner_file, "OWNER").unwrap();
    symlink(hidden.join("key"), git_dir.join("index")).unwrap();

    assert!(copy_out(&git_dir, "index", &hidden.join("copy")).is_err());
    assert!(!hidden.join("copy").exists());

    std::fs::remove_file(git_dir.join("index")).unwrap();
    std::fs::write(git_dir.join("index"), "DIRC").unwrap();
    std::fs::File::options()
        .write(true)
        .open(git_dir.join("index"))
        .unwrap()
        .set_modified(modified)
        .unwrap();
    symlink(&owner_file, hidden.join("planted")).unwrap();

    let through_link = copy_out(&git_dir, "index", &hidden.join("planted"));
    let copied = copy_out(&git_dir, "index", &hidden.join("copy"));

    assert!(through_link.is_err());
    assert_eq!(std::fs::read_to_string(&owner_file).unwrap(), "OWNER");
    assert!(copied.is_ok());
    assert_eq!(std::fs::read_to_string(hidden.join("copy")).unwrap(), "DIRC");
    assert_eq!(
        std::fs::metadata(hidden.join("copy")).unwrap().modified().unwrap(),
        modified
    );
}

/// A parent swapped for a link after the path checks: the write by dir fd refuses it.
#[test]
#[cfg(target_os = "linux")]
fn a_parent_link_planted_after_the_checks_carries_0_writes_outside() {
    let root = crate::infra::fixture::temp_dir("agent-files-late-link");
    let outside = crate::infra::fixture::temp_dir("agent-files-late-outside");

    symlink(&outside, root.join("tests")).unwrap();
    std::fs::create_dir(root.join("real")).unwrap();

    let through_link = create_beneath(&root, "tests/a_test.rs");
    let nested = create_beneath(&root, "real/b_test.rs");
    let top = create_beneath(&root, "c_test.rs");

    assert!(through_link.is_some_and(|opened| opened.is_err()));
    assert!(!outside.join("a_test.rs").exists());
    assert!(nested.is_some_and(|opened| opened.is_ok()));
    assert!(top.is_some_and(|opened| opened.is_ok()));
    assert!(root.join("real/b_test.rs").exists());
}

/// A FIFO planted at the name: the write fails at once, with or without a reader.
#[test]
fn a_fifo_at_the_name_fails_the_write_at_once() {
    let root = crate::infra::fixture::temp_dir("agent-files-write-fifo");
    let fifo = std::ffi::CString::new(root.join("a_test.rs").display().to_string()).unwrap();

    // SAFETY: mkfifo(3) of a NUL-terminated path.
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);

    let started = std::time::Instant::now();

    let written = write_inside(&root, "a_test.rs", b"x");

    assert!(written.is_err());
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
}

/// A file over the limit is not read for a later write: half of it would replace the whole.
#[test]
fn a_file_over_the_limit_is_not_read_in_part() {
    let root = crate::infra::fixture::temp_dir("agent-files-huge");
    let file = std::fs::File::create(root.join("huge.json")).unwrap();

    file.set_len(READ_MAX).unwrap();

    assert_eq!(
        read_regular(&root, "huge.json").map(|bytes| bytes.len() as u64),
        Some(READ_MAX)
    );

    file.set_len(READ_MAX + 1).unwrap();

    assert_eq!(read_regular(&root, "huge.json"), None);
    assert_eq!(
        read_head(&root, "huge.json").map(|bytes| bytes.len() as u64),
        Some(READ_MAX)
    );
}
