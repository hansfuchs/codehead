use std::process::Command;
use std::time::{Duration, Instant};

use super::*;
use crate::infra::fixture::own_copy;

/// argc 2, the exec path, padding, 2 arguments, 2 variables, the end: the 2 variables.
#[test]
fn the_environment_follows_the_arguments() {
    let mut area = 2_i32.to_ne_bytes().to_vec();

    area.extend_from_slice(b"/bin/sleep\0\0\0\0sleep\x0030\0A=1\0CODEHEAD_THREAD=t\0\0junk\0");

    let environ = environ_of_procargs(&area).unwrap();

    assert_eq!(environ, b"A=1\0CODEHEAD_THREAD=t".to_vec());
}

/// An area too short for argc: None, 0 panic.
#[test]
fn a_short_area_is_none() {
    let environ = environ_of_procargs(&[1, 0]);

    assert_eq!(environ, None);
}

/// A hidden environment takes the value of the nearest readable parent; a readable parent
/// without the variable, or 1 the scan did not see: 0 value.
#[test]
fn a_hidden_environment_takes_the_value_of_its_parent() {
    let seen = HashMap::from([
        (10, Seen::Value("t".into())),
        (11, Seen::Hidden),
        (12, Seen::Hidden),
        (20, Seen::Without),
        (21, Seen::Hidden),
        (31, Seen::Hidden),
    ]);
    let parents = HashMap::from([(11, 10), (12, 11), (21, 20), (31, 30)]);
    let parent = |pid: u32| parents.get(&pid).copied();

    let values: Vec<Option<String>> = [10, 12, 21, 31].map(|pid| inherited(pid, &seen, parent)).into();

    assert_eq!(values, vec![Some("t".into()), Some("t".into()), None, None]);
}

/// A shell with a variable, its `sleep` child (macOS: an Apple binary, its environment hidden):
/// both found with the value.
#[test]
fn a_process_and_its_child_are_found() {
    let shell = if cfg!(target_os = "macos") {
        "/bin/zsh"
    } else {
        "/bin/sh"
    };

    let name = format!("CODEHEAD_ENVIRON_TEST_{}", std::process::id());
    let mut child = Command::new(own_copy("environ-shell", shell))
        .args(["-c", "/bin/sleep 30; true"])
        .env(&name, "here")
        .spawn()
        .unwrap();

    let started = Instant::now();
    let mut found = values(&name);

    while found.len() < 2 && started.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(20));
        found = values(&name);
    }

    let pids: Vec<u32> = found.iter().map(|(pid, _)| *pid).collect();
    let _ = crate::infra::process::end_all(&pids, Duration::from_secs(1));
    let _ = child.wait();

    if found.is_empty() {
        // a sandbox (Seatbelt) can refuse the process scan: 0 to check here
        eprintln!("skipped: 0 process environment readable");
        return;
    }

    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found.contains(&(child.id(), "here".to_string())), "{found:?}");
    assert!(found.iter().all(|(_, value)| value == "here"));
    assert!(!alive(child.id()));
}
