use super::{read_record, write_atomic, write_private};

/// A record that does not parse is set aside, never overwritten by the next save.
#[test]
fn an_unreadable_record_is_set_aside() {
    let dir = std::env::temp_dir().join(format!("codehead-record-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("ledger.json");

    write_atomic(&path, b"{\"runs\": [\"from a newer codehead\"").unwrap();

    let value: std::collections::BTreeMap<String, u32> = read_record(&path);
    let aside: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();

    assert!(value.is_empty());
    assert!(!path.exists());
    assert!(
        aside.iter().any(|name| name.starts_with("ledger.json.unreadable-")),
        "{aside:?}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// A write leaves 0 temp file; a private write is the owner's only.
#[test]
fn writes_leave_0_temp_file_and_private_ones_stay_the_owners() {
    use std::os::unix::fs::PermissionsExt;

    let dir = std::env::temp_dir().join(format!("codehead-write-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    write_atomic(&dir.join("a.json"), b"1").unwrap();
    write_private(&dir.join("b.json"), b"2").unwrap();

    let names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    let mode = std::fs::metadata(dir.join("b.json")).unwrap().permissions().mode() & 0o777;

    assert_eq!(names.len(), 2, "{names:?}");
    assert_eq!(mode, 0o600);

    let _ = std::fs::remove_dir_all(&dir);
}
