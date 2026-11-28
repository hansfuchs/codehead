use std::sync::mpsc;
use std::time::Duration;

use super::Runs;

static RUNS: Runs = Runs::new();

/// A request during a run joins its next round with its names; then the thread is free.
#[test]
fn a_request_during_a_run_joins_the_next_round() {
    let (rounds, seen) = mpsc::channel();
    let (go, wait) = mpsc::channel::<()>();
    let gate = std::sync::Mutex::new(Some(wait));

    RUNS.start("t", vec!["a".into()], move |names| {
        // the 1st round waits until the 2nd request is in
        if let Some(wait) = gate.lock().unwrap().take() {
            wait.recv().unwrap();
        }

        rounds.send(names.to_vec()).unwrap();
    });

    RUNS.start("t", vec!["b".into()], |_| panic!("1 run at a time"));
    go.send(()).unwrap();

    let first = seen.recv_timeout(Duration::from_secs(5)).unwrap();
    let second = seen.recv_timeout(Duration::from_secs(5)).unwrap();

    assert_eq!(first, ["a"]);
    assert_eq!(second, ["a", "b"]);
}
