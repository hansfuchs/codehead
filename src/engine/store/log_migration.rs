//! Older thread logs to the current format, once per data dir, on the host at start:
//! - a `prefix` event before each `session` event (logs from before codehead logged the prefix).
//! - `flow_step` tool calls renamed to `codehead__flow`.
//!
//! Every other line stays byte for byte. A thread with a live host waits for the next start.

use serde_json::Value;

use super::{Thread, all, events_path, threads_dir, write_atomic};

/// The marker: all logs in the data dir are in the current format.
const DONE: &str = ".logs-v2";

/// Migrates the logs once: 0 work when the marker is there.
pub(crate) fn run() {
    let marker = threads_dir().join(DONE);
    if marker.exists() {
        return;
    }

    let mut waiting = 0;

    for thread in all() {
        if crate::engine::client::alive(&thread.id) {
            waiting += 1;
            continue;
        }

        let path = events_path(&thread.id);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Some(migrated) = migrate(&text, |agent| prefix_today(&thread, agent)) else {
            continue;
        };

        if let Err(error) = write_atomic(&path, migrated.as_bytes()) {
            crate::engine::trace(&format!("log migration {}: {error}", thread.id));
            waiting += 1;
        }
    }

    if waiting == 0 {
        let _ = std::fs::write(&marker, b"");
    }
}

/// TEXT in the current format, or None: TEXT is current. PREFIX: an agent's prefix (system, tools
/// bytes).
pub(crate) fn migrate(text: &str, prefix: impl Fn(&str) -> (u64, u64)) -> Option<String> {
    let add_prefix = !text.contains("\"kind\":\"prefix\"");
    let rename = text.contains("flow_step");
    if !add_prefix && !rename {
        return None;
    }

    let mut out = String::with_capacity(text.len() + text.len() / 50);

    for line in text.split_inclusive('\n') {
        let Ok(mut event) = serde_json::from_str::<Value>(line) else {
            out.push_str(line);
            continue;
        };

        if add_prefix && kind_is(&event, "session") {
            out.push_str(&prefix_line(&event, &prefix));
        }

        if rename && rename_sequence(&mut event) {
            out.push_str(&event.to_string());
            out.push('\n');
            continue;
        }

        out.push_str(line);
    }

    (out != text).then_some(out)
}

fn kind_is(event: &Value, kind: &str) -> bool {
    event.get("kind").and_then(Value::as_str) == Some(kind)
}

/// The `prefix` event before the `session` EVENT: same time, same agent.
fn prefix_line(event: &Value, prefix: &impl Fn(&str) -> (u64, u64)) -> String {
    let agent = event.get("agent").and_then(Value::as_str).unwrap_or_default();
    let (system, tools) = prefix(agent);
    let line = serde_json::json!({
        "ts": event.get("ts").cloned().unwrap_or(Value::from(0)),
        "agent": agent,
        "kind": "prefix",
        "system": system,
        "tools": tools,
    });

    format!("{line}\n")
}

/// True: EVENT was a `flow_step` tool call, now `codehead__flow`.
fn rename_sequence(event: &mut Value) -> bool {
    if !kind_is(event, "tool") {
        return false;
    }

    let Some(name) = event.get("name").and_then(Value::as_str) else {
        return false;
    };
    let Some(head) = name.strip_suffix("flow_step") else {
        return false;
    };

    let renamed = format!("{head}flow");

    event["name"] = Value::from(renamed);

    true
}

/// AGENT's codehead prefix today: the best guess for a session codehead did not log. An agent
/// gone from the roster: the lead's.
fn prefix_today(thread: &Thread, agent: &str) -> (u64, u64) {
    let tools = crate::engine::mcp::schema_bytes() as u64;
    let found = crate::engine::roster::get(agent)
        .or_else(|| thread.agents.first().and_then(|lead| crate::engine::roster::get(lead)));
    let system = found.map_or(0, |found| system_bytes(&found, thread));

    (system, tools)
}

fn system_bytes(agent: &crate::engine::roster::Agent, thread: &Thread) -> u64 {
    crate::engine::harness::system_prompt(agent, thread).len() as u64
}

#[cfg(test)]
#[path = "log_migration_tests.rs"]
mod tests;
