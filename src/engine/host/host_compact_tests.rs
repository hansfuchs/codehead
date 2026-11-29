use super::*;

fn turn_end(ctx: u64, window: u64) -> Kind {
    Kind::TurnEnd {
        cost: 0.0,
        input: 0,
        output: 0,
        cache_read: 0,
        cache_write: 0,
        ctx,
        window,
        ms: 0,
        error: None,
    }
}

fn saved_thread(agents: Vec<String>) -> store::Thread {
    let thread = store::Thread::new("compact", "task", Path::new("/tmp"), agents);

    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    thread
}

/// The share of each agent is its last turn end's context over its window; 0 window: unknown.
#[test]
fn context_shares_take_the_last_turn_end_per_agent() {
    let _env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let thread = saved_thread(vec!["ada".into(), "bob".into()]);

    for (agent, ctx, window) in [("ada", 20, 100), ("ada", 70, 100), ("bob", 50, 0)] {
        store::append(&thread.id, &Event::new(Some(agent), turn_end(ctx, window))).unwrap();
    }

    let shares = super::compact::context_shares(&thread.id);

    assert_eq!(shares.get("ada"), Some(&70));
    assert_eq!(shares.get("bob"), None);
}

/// An agent under `min_share` stays as it is: 0 session starts, 0 compaction.
#[test]
fn compact_skips_agents_under_the_min_share() {
    let _env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut thread = saved_thread(vec!["ada".into()]);

    thread.sessions.insert("ada".into(), "session-1".into());
    thread.save().unwrap();
    store::append(&thread.id, &Event::new(Some("ada"), turn_end(30, 100))).unwrap();
    let (htx, _harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);

    let reply = host.cmd(&json!({"op": "compact", "min_share": 50})).unwrap();

    assert_eq!(reply["compacted"], json!([]));
    assert_eq!(reply["skipped"], json!(["ada"]));
    assert!(host.sessions.is_empty());
}

/// The summary of a restart compaction goes on top of the agent's next message, once.
#[test]
fn the_carry_goes_with_the_next_message_once() {
    let _env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut thread = saved_thread(vec!["ada".into()]);

    thread.carry.insert("ada".into(), "## Goal\n\nship it".into());
    thread.save().unwrap();
    let (htx, _harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);

    let first = host.take_carry("ada", "next step");
    let second = host.take_carry("ada", "next step");

    assert!(first.starts_with("[codehead compact]"));
    assert!(first.contains("ship it") && first.ends_with("next step"));
    assert_eq!(second, "next step");
}

/// A cold cache at a heavy context compacts first; a warm cache or a light context goes as is.
#[test]
fn cold_and_heavy_needs_both_a_cold_cache_and_a_heavy_context() {
    let hour = 3_600_000;
    let heavy = crate::domain::cache::HEAVY_TOKENS;

    let cases = [
        super::compact::cold_and_heavy("claude", 1, heavy, 1 + hour),
        super::compact::cold_and_heavy("claude", 1, heavy, hour / 2),
        super::compact::cold_and_heavy("claude", 1, heavy - 1, 1 + hour),
    ];

    assert_eq!(cases, [true, false, false]);
}
