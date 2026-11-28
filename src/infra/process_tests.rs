use std::process::Command;
use std::time::{Duration, Instant};

use super::run;

#[test]
fn input_goes_on_stdin_output_comes_back() {
    let mut command = Command::new("sh");

    command.args(["-c", "cat; echo err >&2"]);

    let done = run(command, Some(b"hello"), Duration::from_secs(5)).unwrap();

    assert!(done.success());
    assert_eq!(done.stdout, b"hello");
    assert_eq!(done.stderr, b"err\n");
}

/// A child past its deadline ends with its group; a child that leaves a background process
/// holding the pipes never blocks the caller.
#[test]
fn a_late_child_and_its_background_end() {
    let mut late = Command::new("sh");
    let mut leaves = Command::new("sh");

    late.args(["-c", "sleep 30"]);
    leaves.args(["-c", "sleep 30 & echo started"]);
    let started = Instant::now();

    let killed = run(late, None, Duration::from_millis(200)).unwrap();
    let left = run(leaves, None, Duration::from_secs(5)).unwrap();

    assert!(killed.timed_out && killed.code.is_none());
    assert!(left.success());
    assert_eq!(left.stdout, b"started\n");
    assert!(started.elapsed() < Duration::from_secs(10));
}

/// A child leads a session of its own (0 terminal: an ssh passphrase prompt fails at once).
#[cfg(target_os = "linux")]
#[test]
fn a_child_runs_in_its_own_session() {
    let mut command = Command::new("sh");

    // fields 1 and 6 of /proc/self/stat: the pid and the session id
    command.args(["-c", "cut -d' ' -f1,6 /proc/$$/stat"]);

    let done = run(command, None, Duration::from_secs(5)).unwrap();
    let text = String::from_utf8_lossy(&done.stdout);
    let ids: Vec<&str> = text.split_whitespace().collect();

    assert_eq!(ids.len(), 2, "{text}");
    assert_eq!(ids[0], ids[1], "the child is its session's leader");
}
