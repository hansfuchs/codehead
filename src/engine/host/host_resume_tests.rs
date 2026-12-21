use std::os::unix::process::CommandExt;

use super::resume::{CUT_NOTE, resume_at, retry_allowed};
use super::tests::test_host;
use super::*;

#[test]
fn the_resume_time_comes_from_the_reset_in_the_error() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    // 0 limits file in the test data dir: the error's `resets 1:50pm`
    let now = crate::engine::now_ms();
    let at = resume_at(
        "You've hit your 5-hour limit · resets 1:50pm (Europe/Berlin)",
        now,
        "claude",
    );

    assert!(at > now && at <= now + 86_400_000 + 60_000, "{at} {now}");
    assert_eq!(crate::domain::chat::clock(at - 60_000), "13:50");

    // 0 reset in the text: 30 min (+ 1)
    assert_eq!(resume_at("usage limit reached", now, "codex"), now + 31 * 60_000);

    drop(env_lock);
}

/// A date after `resets` is no hour; a limit other than the 5-hour one reads its time too.
#[test]
fn a_reset_date_is_not_read_as_a_clock_time() {
    let _env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let now = crate::engine::now_ms();

    let dated = resume_at("weekly limit reached · resets 23 Dec", now, "claude");
    let timed = resume_at("weekly limit reached · resets 9am", now, "claude");

    assert_eq!(dated, now + 31 * 60_000);
    assert_eq!(crate::domain::chat::clock(timed - 60_000), "09:00");
}

const LIMIT: &str = "You've hit your 5-hour limit · resets 1:50pm (Europe/Berlin)";

fn turn_end(error: Option<&str>) -> Out {
    Out::Event(Kind::TurnEnd {
        cost: 0.0,
        input: 0,
        output: 0,
        cache_read: 0,
        cache_write: 0,
        ctx: 0,
        window: 0,
        ms: 0,
        error: error.map(String::from),
    })
}

fn text(text: &str) -> Out {
    Out::Event(Kind::Text { text: text.into() })
}

/// A thread whose agent nia runs in a fake harness (it swallows its messages).
fn limited_host(title: &str) -> Host {
    let nia: crate::engine::roster::Agent = toml::from_str("").unwrap();
    let nia = crate::engine::roster::Agent {
        name: "nia".into(),
        ..nia
    };

    crate::engine::roster::save(&nia).unwrap();
    let thread = store::Thread::new(title, "task", Path::new("/tmp"), vec!["nia".into()]);

    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    let (htx, _harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);

    host.sessions.insert("nia".into(), fake_session(&nia, &thread));

    host
}

/// The session of ADA on THREAD, its stamps as of now: `ensure` keeps it.
fn fake_session(nia: &crate::engine::roster::Agent, thread: &store::Thread) -> Live {
    let child = std::process::Command::new("sleep")
        .arg("30")
        .stdin(std::process::Stdio::piped())
        .process_group(0)
        .spawn()
        .unwrap();

    Live {
        session: crate::engine::harness::Session::on(child),
        busy: true,
        interrupted: false,
        mcp: crate::engine::servers::stamp(nia),
        access: super::sessions::access_stamp(thread),
        login: nia.login(),
        signed: crate::engine::accounts::stamp(&nia.harness, None),
        exited: None,
        behind: super::compact::Behind::default(),
    }
}

fn end(mut host: Host) {
    for live in host.sessions.values_mut() {
        live.session.kill();
    }
}

/// The states of the log's resumes, `waits` for a wait.
fn resumes(host: &Host) -> Vec<String> {
    store::events(&host.id)
        .into_iter()
        .filter_map(|event| match event.kind {
            Kind::Resume { at, state, .. } => Some(if at > 0 { "waits".into() } else { state }),
            _ => None,
        })
        .collect()
}

fn reset_comes(host: &mut Host) {
    host.resume.get_mut("nia").unwrap().set_due();
    host.run_resumes();
}

/// The lost `continue` of 2026-12-19: limit, reset, a compaction before the message. Its turn end
/// left the agent idle, a newer build ended the host, the message went with it.
#[test]
fn an_agent_goes_on_after_its_limit_also_behind_a_compaction() {
    let _env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut host = limited_host("limit");

    host.harness("nia".into(), turn_end(Some(LIMIT)));

    assert!(!host.sessions["nia"].busy && host.resume.contains_key("nia"));

    host.sessions.get_mut("nia").unwrap().behind.compacts();
    reset_comes(&mut host);
    host.harness("nia".into(), turn_end(None));

    let busy_after_summary = host.sessions["nia"].busy;
    let on_disk = store::load(&host.id).unwrap().resume.contains_key("nia");

    host.harness("nia".into(), text("going on"));
    host.harness("nia".into(), turn_end(None));

    assert!(busy_after_summary, "the message's turn is next");
    assert!(on_disk, "the wait stays until the agent worked");
    assert!(!host.sessions["nia"].busy && host.resume.is_empty());
    assert!(store::load(&host.id).unwrap().resume.is_empty());
    assert_eq!(resumes(&host), ["waits", "back"]);

    end(host);
}

/// A message whose turn never starts behind the compaction goes again once, never a started one.
#[test]
fn a_message_left_behind_a_compaction_goes_again_once() {
    let _env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut host = limited_host("behind");
    let behind = &mut host.sessions.get_mut("nia").unwrap().behind;

    behind.compacts();
    behind.sent("go on");

    assert!(behind.compaction_ended(0.2));

    behind.set_overdue();
    let first = behind.take_overdue();

    behind.set_overdue();
    let second = behind.take_overdue();

    behind.compacts();
    behind.sent("more");
    behind.compaction_ended(0.1);
    behind.started();
    behind.set_overdue();
    let started = behind.take_overdue();
    let cost = behind.take_cost();

    assert_eq!(first.as_deref(), Some("go on"));
    assert_eq!((second, started), (None, None));
    assert!((cost - 0.3).abs() < 1e-9, "{cost}");

    end(host);
}

#[test]
fn a_continue_that_fails_three_times_asks_the_owner() {
    let _env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut host = limited_host("failing");

    host.harness("nia".into(), turn_end(Some(LIMIT)));

    for _ in 0..3 {
        assert!(host.resume.contains_key("nia"));

        reset_comes(&mut host);
        host.harness("nia".into(), turn_end(Some("API error 529")));
    }

    assert!(host.resume.is_empty());
    assert_eq!(resumes(&host), ["waits", "failed"]);

    end(host);
}

/// The limit again right after the reset: the next wait, its tries from 0.
#[test]
fn a_new_limit_starts_a_new_wait() {
    let _env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut host = limited_host("again");

    host.harness("nia".into(), turn_end(Some(LIMIT)));
    reset_comes(&mut host);
    host.harness("nia".into(), text(LIMIT));
    host.harness("nia".into(), turn_end(Some(LIMIT)));

    assert_eq!(resumes(&host), ["waits", "waits"]);
    assert!(host.resume.contains_key("nia"));

    end(host);
}

/// A sub-thread whose agent waits for its limit is neither done nor failed.
#[test]
fn a_sub_thread_waits_for_the_limit_of_its_agent() {
    let _env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut host = limited_host("kid");

    host.harness("nia".into(), turn_end(Some(LIMIT)));
    host.kid_check();
    let waits = (host.kid.idle_at.is_some(), host.kid.failed.clone());

    reset_comes(&mut host);
    host.harness("nia".into(), text("done"));
    host.harness("nia".into(), turn_end(None));

    assert_eq!(waits, (false, None));
    assert!(host.resume.is_empty() && host.kid.failed.is_none());

    end(host);
}

#[test]
fn a_sub_threads_wait_shows_in_its_main_thread() {
    let _env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut host = limited_host("main");
    let wait = |id: &str| json!({"op": "sub_wait", "id": id, "title": "review", "agent": "bob", "at": 5, "state": ""});

    store::update(&host.id, |thread| thread.kids.push("kid1".into())).unwrap();
    host.cmd(&wait("stranger")).unwrap();
    host.cmd(&wait("kid1")).unwrap();

    let subs: Vec<String> = store::events(&host.id)
        .into_iter()
        .filter_map(|event| match event.kind {
            Kind::Resume { sub, .. } => Some(sub),
            _ => None,
        })
        .collect();

    assert_eq!(subs, ["review"]);

    end(host);
}

#[test]
fn a_cut_turn_resumes_once_fresh_never_after_its_own_retry() {
    let prompt = |from: &str, text: &str| {
        store::Event::new(
            None,
            Kind::Prompt {
                from: from.into(),
                to: vec!["nia".into()],
                text: text.into(),
            },
        )
    };

    let start = || store::Event::new(Some("nia"), Kind::TurnStart);
    let mut events = vec![prompt("owner", "fix the bug"), start()];
    let now = crate::engine::now_ms();

    let first = retry_allowed("nia", &events, now);
    let stale = retry_allowed("nia", &events, now + 31 * 60_000);

    events.extend([prompt("codehead", CUT_NOTE), start()]);
    let second = retry_allowed("nia", &events, now);

    events.extend([prompt("owner", "go on"), start()]);
    let third = retry_allowed("nia", &events, now);

    assert!(first);
    assert!(!stale);
    assert!(!second);
    assert!(third);
}
