use super::*;

fn message(news: News) -> Message {
    Message {
        thread: "1".into(),
        agent: "KIRA".into(),
        news,
    }
}

#[test]
fn every_window_answers_and_a_dead_one_goes() {
    let dir = crate::infra::fixture::temp_dir("link");
    let dead = dir.join("editor-1.sock");

    drop(UnixListener::bind(&dead).unwrap());
    serve(&dir.join("editor-2.sock"), |message| match message.news {
        News::Claim { file } if file.ends_with("mine.rs") => Answer::Wait { why: "unsaved".into() },
        News::Claim { .. } => Answer::Locked,
        _ => Answer::Free,
    });

    let claim = |file: &str| message(News::Claim { file: file.into() });
    let mine = ask_in(&dir, &claim("/repo/mine.rs"));
    let free = ask_in(&dir, &claim("/repo/other.rs"));

    assert_eq!(mine, [Answer::Wait { why: "unsaved".into() }]);
    assert_eq!(free, [Answer::Locked]);
    assert!(!dead.exists());
}

/// A window that hangs is never taken for one with 0 unsaved text.
#[test]
fn a_silent_window_makes_the_agent_wait() {
    let dir = crate::infra::fixture::temp_dir("link-silent");
    let _hangs = UnixListener::bind(dir.join("editor-3.sock")).unwrap();

    let started = Instant::now();
    let first = ask_in(&dir, &message(News::Ended));
    let again = ask_in(&dir, &message(News::Ended));

    assert_eq!(first, [Answer::silent()]);
    assert_eq!(again, first);
    assert!(started.elapsed() < ANSWER * 2);
}
