use super::*;

#[test]
fn the_subcommand_comes_after_the_git_options() {
    let os_args = |words: &[&str]| words.iter().map(OsString::from).collect::<Vec<_>>();

    assert_eq!(
        split_args(&os_args(&["push", "-u", "origin", "HEAD"])).1.as_deref(),
        Some("push")
    );
    assert_eq!(
        split_args(&os_args(&["-C", "/x", "-c", "a=b", "push"])),
        (os_args(&["-C", "/x", "-c", "a=b"]), Some("push".into()))
    );
    assert_eq!(split_args(&os_args(&["--no-pager", "log"])).1.as_deref(), Some("log"));
    assert_eq!(
        split_args(&os_args(&["-C", "push", "status"])).1.as_deref(),
        Some("status")
    );
    assert_eq!(split_args(&os_args(&["--version"])).1, None);
}

#[test]
fn one_holder_at_a_time_a_dead_one_frees_the_lock() {
    let dir = crate::infra::fixture::temp_dir("pushlock");

    let guard = acquire_in(&dir, "GIGAS", std::process::id()).unwrap();

    assert_eq!(held_in(&dir).map(|holder| holder.by).as_deref(), Some("GIGAS"));
    assert_eq!(acquire_in(&dir, "you", std::process::id()).unwrap_err().by, "GIGAS");

    drop(guard);

    assert!(freed(&dir));

    // a holder that crashed: its text stays, its flock went with its process
    std::fs::write(dir.join(FILE), r#"{"pid": 1, "by": "ADA", "at": 0}"#).unwrap();

    assert!(held_in(&dir).is_none());
    assert!(acquire_in(&dir, "you", std::process::id()).is_ok());

    // a holder in another process: held until that process ends
    let mut other = Command::new("flock").arg(dir.join(FILE)).args(["sleep", "2"]).spawn();

    if let Ok(child) = &mut other {
        std::thread::sleep(std::time::Duration::from_millis(300));

        assert!(acquire_in(&dir, "you", std::process::id()).is_err());

        child.wait().unwrap();

        assert!(acquire_in(&dir, "you", std::process::id()).is_ok());
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// The lock in DIR is free within 1 s: a child another test forks in parallel holds a copy of
/// the lock's descriptor until its exec closes it (`O_CLOEXEC` acts at exec, not at fork).
fn freed(dir: &std::path::Path) -> bool {
    (0..100).any(|_| {
        let free = held_in(dir).is_none();

        if !free {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        free
    })
}
