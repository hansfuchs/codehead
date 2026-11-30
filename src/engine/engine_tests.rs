use super::{owner_run_dir, read_record, sweep_host_temp, write_atomic, write_private};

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

/// A host temp file a crash left (over a day old) goes; a fresh one stays.
#[test]
fn the_host_temp_sweep_removes_only_files_over_a_day_old() {
    let dir = crate::infra::fixture::temp_dir("host-temp-sweep");
    let old = dir.join("index-old");
    let fresh = dir.join("index-fresh");

    std::fs::write(&old, "x").unwrap();
    std::fs::write(&fresh, "x").unwrap();
    let two_days = std::time::SystemTime::now() - std::time::Duration::from_hours(48);

    std::fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(two_days)
        .unwrap();

    sweep_host_temp(&dir);

    assert!(!old.exists());
    assert!(fresh.exists());
}

/// An agent's own TMPDIR never moves the host's run dir: the host's run dir in its env wins.
#[test]
fn an_agent_finds_the_host_run_dir_from_its_env() {
    let agent_temp = std::path::Path::new("/var/folders/xx/T/codehead-6b0d7de58aff6efa-REGI");

    let handed = owner_run_dir(Some("/tmp/codehead-501".into()), None, agent_temp);
    let empty = owner_run_dir(Some("".into()), Some("/run/user/501".into()), agent_temp);
    let fallback = owner_run_dir(None, None, agent_temp);

    assert_eq!(handed, std::path::PathBuf::from("/tmp/codehead-501"));
    assert_eq!(empty, std::path::PathBuf::from("/run/user/501/codehead"));
    assert!(fallback.starts_with(agent_temp));
}
