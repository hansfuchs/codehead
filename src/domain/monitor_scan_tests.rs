use super::*;
use crate::domain::monitors::parse;
use crate::engine::store::Thread;

/// A thread with 0 event, its id. The caller holds `ENV_LOCK`.
fn thread() -> String {
    let thread = Thread::new("scan", "x", std::path::Path::new("/tmp"), vec!["ada".into()]);

    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    thread.id
}

fn log(id: &str, ts: u64, kind: Kind) {
    let event = Event {
        ts,
        agent: Some("ada".into()),
        kind,
    };

    store::append(id, &event).unwrap();
}

fn background(id: &str, ts: u64, call: &str, task: &str) {
    let input = json!({"command": "run ci", "run_in_background": true});

    log(
        id,
        ts,
        Kind::Tool {
            id: call.into(),
            name: "Bash".into(),
            input,
        },
    );
    log(
        id,
        ts,
        Kind::ToolResult {
            id: call.into(),
            output: format!("Command running in background with ID: {task}."),
            ok: true,
        },
    );
}

fn prefix(id: &str, ts: u64) {
    log(id, ts, Kind::Prefix { system: 1, tools: 1 });
}

fn turn_end() -> Kind {
    serde_json::from_value(json!({"kind": "turn_end", "cost": 0.0, "input": 0, "output": 0, "cache_read": 0, "cache_write": 0, "ctx": 0, "ms": 0})).unwrap()
}

fn ids(id: &str) -> Vec<String> {
    let now = crate::engine::now_ms();

    parse(&rows(id, &["ada".into()]), now)
        .into_iter()
        .map(|watch| watch.id)
        .collect()
}

/// The harness ran again (`Kind::Prefix`): the tasks of its run before ended with it.
#[test]
fn a_harness_restart_ends_the_watches_of_its_run_before() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let id = thread();
    let now = crate::engine::now_ms();

    prefix(&id, now - 3000);
    background(&id, now - 2000, "c1", "old");

    assert_eq!(ids(&id), ["old"]);

    prefix(&id, now - 1000);
    background(&id, now, "c2", "new");

    assert_eq!(ids(&id), ["new"]);
    assert_eq!(rows(&id, &[]), Vec::<Value>::new());

    let _ = store::delete(&id);
}

/// codex: 0 background flag. A command with 0 result at its turn's end runs on: a watch until
/// its result comes in.
#[test]
fn a_codex_command_that_outlives_its_turn_is_a_watch_until_its_result() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let id = thread();
    let now = crate::engine::now_ms();
    let execute = |command: &str| json!({"command": command, "cwd": "/w", "_kind": "execute"});
    let result = |call: &str| Kind::ToolResult {
        id: call.into(),
        output: "ok".into(),
        ok: true,
    };

    log(
        &id,
        now,
        Kind::Tool {
            id: "fast".into(),
            name: "Bash".into(),
            input: execute("cargo test"),
        },
    );
    log(&id, now, result("fast"));
    log(
        &id,
        now,
        Kind::Tool {
            id: "serve".into(),
            name: "Bash".into(),
            input: execute("pnpm dev"),
        },
    );

    assert!(ids(&id).is_empty(), "the turn runs: 0 watch yet");

    log(&id, now, turn_end());
    let watches = parse(&rows(&id, &["ada".into()]), now);

    assert_eq!(watches.len(), 1);
    assert_eq!(
        (watches[0].id.as_str(), watches[0].command.as_str()),
        ("serve", "pnpm dev")
    );
    assert!(watches[0].expires.is_some(), "0 end notice: 30 min at most");

    log(&id, now, result("serve"));

    assert_eq!(ids(&id), Vec::<String>::new());

    let _ = store::delete(&id);
}

/// A 2nd read takes the new events only; a log rewritten (a new file) reads again from 0.
#[test]
fn reads_go_on_from_the_last_byte_and_restart_on_a_rewrite() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let id = thread();
    let now = crate::engine::now_ms();

    background(&id, now, "c1", "one");

    assert_eq!(ids(&id), ["one"]);

    background(&id, now, "c2", "two");

    assert_eq!(ids(&id), ["one", "two"]);

    let path = store::events_path(&id);
    let lines = std::fs::read_to_string(&path).unwrap();
    let second = lines.lines().skip(2).collect::<Vec<_>>().join("\n") + "\n";
    let copy = path.with_extension("new");

    std::fs::write(&copy, format!("{second}{second}")).unwrap();
    std::fs::rename(&copy, &path).unwrap();

    assert_eq!(ids(&id), ["two"]);

    let _ = store::delete(&id);
}
