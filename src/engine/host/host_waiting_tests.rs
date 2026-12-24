use super::super::Kind;
use super::super::resume_tests::{end, limited_host, turn_end};
use super::store;

fn waiting(host: &super::Host) -> Vec<(String, String)> {
    store::load(&host.id).unwrap().waiting
}

fn message(text: &str) -> (String, String) {
    ("nia".into(), text.into())
}

/// A message behind a running setup is in thread.json until it goes out; the next host sends it.
#[test]
fn a_waiting_message_survives_the_host() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut host = limited_host("waiting survives");

    host.setup_running = true;
    host.deliver("nia", "hold this").unwrap();

    assert_eq!(waiting(&host), [message("hold this")]);

    // the next host: its lists are empty, the setup runs again
    host.queue.clear();
    let stored = store::load(&host.id).unwrap();

    host.restore_waiting(&stored);

    assert_eq!(host.queue, [message("hold this")]);
    assert_eq!(waiting(&host), [message("hold this")]);

    host.setup_running = false;
    host.release_queue(None);

    assert!(waiting(&host).is_empty() && host.queue.is_empty());

    end(host);
    drop(env_lock);
}

/// A replaced agent's messages go to its replacement, a removed agent's are gone, with its limit wait.
#[test]
fn a_leaving_agent_hands_its_messages_on() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut host = limited_host("waiting leaves");

    host.queue = vec![message("one"), ("bob".into(), "his".into())];
    host.held = vec![message("two")];
    host.carrying.insert("nia".into(), vec!["three".into()]);

    host.leave_waiting("nia", "eve");

    assert_eq!(host.queue, [("eve".into(), "one".into()), ("bob".into(), "his".into())]);
    assert_eq!(host.held, [("eve".to_string(), "two".to_string())]);
    assert_eq!(host.later, [("eve".to_string(), "three".to_string())]);
    assert!(host.carrying.is_empty());

    host.leave_waiting("eve", "");

    assert_eq!(host.queue, [("bob".to_string(), "his".to_string())]);
    assert!(host.held.is_empty() && host.later.is_empty());

    end(host);
    drop(env_lock);
}

/// While the summary is written the agent's messages wait and its old session stays on record.
#[test]
fn a_restart_compaction_holds_the_messages_until_its_summary() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut host = limited_host("waiting carry");

    store::update(&host.id, |thread| {
        thread.sessions.insert("nia".into(), "old-session".into());
    })
    .unwrap();

    host.carrying.insert("nia".into(), Vec::new());

    host.deliver("nia", "after the summary").unwrap();

    assert_eq!(host.carrying["nia"], ["after the summary"]);
    assert_eq!(waiting(&host), [message("after the summary")]);
    assert!(host.background_runs());
    assert_eq!(store::load(&host.id).unwrap().sessions["nia"], "old-session");
    assert!(host.compact_agent("nia").is_err());

    host.carried("nia");

    assert!(host.carrying.is_empty() && waiting(&host).is_empty());

    end(host);
    drop(env_lock);
}

/// With 0 loop to report to, the compaction is refused and the session goes on.
#[test]
fn a_restart_compaction_without_a_host_loop_keeps_the_session() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut host = limited_host("waiting refused");

    host.inputs = None;
    let refused = host.restart_compact("nia");

    assert!(refused.is_err());
    assert!(host.sessions.contains_key("nia") && host.carrying.is_empty());

    end(host);
    drop(env_lock);
}

/// An agent whose turn fails and whose next turn ends well leaves 0 failure; another agent's stays.
#[test]
fn a_good_turn_clears_only_its_own_agents_failure() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut host = limited_host("kid failures");

    host.kid.failed.insert("bob".into(), "his error".into());
    host.harness("nia".into(), turn_end(Some("model broke")));

    assert_eq!(host.kid.failed.len(), 2);

    host.sessions.get_mut("nia").unwrap().busy = true;
    host.harness("nia".into(), turn_end(None));

    assert_eq!(host.kid.failed.keys().collect::<Vec<_>>(), ["bob"]);

    end(host);
    drop(env_lock);
}

/// A turn cut days ago stays with the owner: its new end line does not make it fresh.
#[test]
fn a_turn_cut_long_ago_is_not_resumed() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut host = limited_host("cut long ago");
    let mut start = store::Event::new(Some("nia"), Kind::TurnStart);

    start.ts -= 86_400_000;
    store::append(&host.id, &start).unwrap();

    store::update(&host.id, |thread| {
        thread.sessions.insert("nia".into(), "old-session".into());
    })
    .unwrap();

    host.close_open_turns();
    let resumed = store::events(&host.id)
        .iter()
        .any(|event| matches!(&event.kind, Kind::Prompt { from, .. } if from == "codehead"));

    assert!(!resumed);

    end(host);
    drop(env_lock);
}
