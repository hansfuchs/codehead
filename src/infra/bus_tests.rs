use super::*;
use std::time::{Duration, Instant};

/// A publish reaches every subscriber; `changed` wakes a wait on a silent fd at once.
#[test]
fn publish_reaches_subscribers_and_changed_wakes_the_loop() {
    let (first, second) = (subscribe(), subscribe());

    let git = Topic::Git(PathBuf::from("/r/.git"), Git::All);

    publish(&git);

    // other tests publish to the same bus: only this test's topic counts
    assert!(first.try_iter().any(|topic| topic == git));
    assert!(second.try_iter().any(|topic| topic == git));

    // a pipe nobody writes: only the wake ends the wait
    let mut fds = [0 as RawFd; 2];

    assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);

    drain();
    let before = version();

    let waker = std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(30));
        changed();
    });

    let at = Instant::now();

    assert!(!wait(fds[0], Duration::from_secs(5)), "0 input: false");
    assert!(at.elapsed() < Duration::from_secs(2), "woken, not timed out");

    waker.join().unwrap();

    assert!(version() > before);

    unsafe {
        libc::close(fds[0]);
        libc::close(fds[1]);
    }
}

/// A subscriber that reads nothing holds each topic once, in publish order; after a read it queues again.
#[test]
fn unread_topics_queue_once_each() {
    let topics = subscribe();
    let log = Topic::Thread("bus-test-once".into(), Part::Log);
    let meta = Topic::Thread("bus-test-once".into(), Part::Meta);

    for _ in 0..10_000 {
        publish(&log);
        publish(&meta);
    }

    let mine = |topics: &Topics| -> Vec<Topic> {
        topics
            .try_iter()
            .filter(|topic| matches!(topic, Topic::Thread(id, _) if id == "bus-test-once"))
            .collect()
    };

    assert_eq!(mine(&topics), [log.clone(), meta]);

    publish(&log);

    assert_eq!(mine(&topics), [log]);
}

/// `recv_timeout`: a topic from another thread ends the wait; 0 topic: None after the wait.
#[test]
fn recv_timeout_wakes_on_publish() {
    let topics = subscribe();
    let work = Topic::Work(PathBuf::from("/bus-test-wake"));
    let sent = work.clone();

    let publisher = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(30));
        publish(&sent);
    });

    let at = Instant::now();
    let got = std::iter::from_fn(|| topics.recv_timeout(Duration::from_secs(5))).find(|topic| *topic == work);

    assert_eq!(got, Some(work));
    assert!(at.elapsed() < Duration::from_secs(2));

    publisher.join().unwrap();

    let quiet = subscribe();

    let none = Topic::Work(PathBuf::from("/bus-test-none"));

    assert_eq!(
        quiet
            .recv_timeout(Duration::from_millis(10))
            .filter(|topic| *topic == none),
        None
    );
}

#[test]
fn a_job_gives_its_result_once() {
    let mut running = Some(job(|| 7));
    let until = Instant::now() + Duration::from_secs(5);
    let mut result = None;

    while result.is_none() && Instant::now() < until {
        result = taken(&mut running);
        std::thread::sleep(Duration::from_millis(1));
    }

    assert_eq!(result, Some(7));
    assert!(running.is_none());
    assert_eq!(taken(&mut running), None);
}
