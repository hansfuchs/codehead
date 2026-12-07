//! The watch calls in a thread's event log, as rows for `monitors::parse`. Each read takes only
//! the events written since the last one: a log grows to MBs, a read runs per log change.
use std::collections::HashMap;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use serde_json::{Value, json};

use crate::engine::store::{self, Event, Kind, Tail};

/// What 1 log holds for the watches, up to the byte read last.
struct Scan {
    tail: Tail,
    /// The log file read (its inode): a rewrite (a new file at the path) reads again from 0.
    file: u64,
    /// Watch rows (Monitor, background command, `TaskStop`, a command still running at its
    /// turn's end), in log order.
    rows: Vec<Value>,
    /// Tool call id → its row.
    at: HashMap<String, usize>,
    /// Commands of a harness with 0 background flag (codex) with 0 result yet, per agent.
    running: HashMap<String, Vec<(String, Value)>>,
    /// Per agent: the start of its harness's last run (`Kind::Prefix`). Its harness ended the
    /// tasks of the runs before: their rows count no more.
    starts: HashMap<String, u64>,
}

impl Scan {
    fn new(id: &str, file: u64) -> Scan {
        Scan {
            tail: Tail::new(id),
            file,
            rows: Vec::new(),
            at: HashMap::new(),
            running: HashMap::new(),
            starts: HashMap::new(),
        }
    }

    fn record(&mut self, event: Event) {
        let Some(agent) = event.agent else {
            return;
        };

        match event.kind {
            Kind::Prefix { .. } => {
                self.starts.insert(agent.clone(), event.ts);
                self.running.remove(&agent);
            }
            Kind::Tool { id, name, input } => self.call(event.ts, &agent, id, &name, &input),
            Kind::ToolResult { id, output, .. } => self.result(&agent, &id, output),
            Kind::TurnEnd { .. } => self.turn_end(&agent, event.ts),
            _ => {}
        }
    }

    fn call(&mut self, timestamp: u64, agent: &str, id: String, name: &str, input: &Value) {
        let watch = name.eq_ignore_ascii_case("monitor")
            || name.ends_with("__monitor")
            || name == "TaskStop"
            || input["run_in_background"] == true;

        if watch {
            self.at.insert(id, self.rows.len());
            self.rows.push(json!({"session": agent, "agent": agent, "harness": "claude", "at": timestamp, "content": {"title": name, "raw_input": input}}));
            return;
        }

        // codex: 0 background flag; a command that outlives its turn runs in the background
        if input["_kind"] == "execute" && input["command"].is_string() {
            let row = json!({"session": agent, "agent": agent, "content": {"title": name, "raw_input": {
                "type": "commandExecution", "processId": id, "status": "inProgress", "command": input["command"]}}});

            self.running.entry(agent.into()).or_default().push((id, row));
        }
    }

    fn result(&mut self, agent: &str, id: &str, output: String) {
        if let Some(calls) = self.running.get_mut(agent) {
            calls.retain(|(call, _)| call != id);
        }

        let Some(&i) = self.at.get(id) else {
            return;
        };

        if self.rows[i]["content"]["raw_input"]["type"] == "commandExecution" {
            self.rows[i]["status"] = json!("completed");
        } else {
            self.rows[i]["content"]["raw_output"] = Value::String(output);
        }
    }

    /// AGENT's turn ended: its commands with 0 result yet run on in the background.
    fn turn_end(&mut self, agent: &str, timestamp: u64) {
        let Some(calls) = self.running.remove(agent) else {
            return;
        };

        let harness =
            crate::engine::roster::get(agent).map_or_else(|| "unknown".to_string(), |profile| profile.harness);

        for (id, mut row) in calls {
            row["at"] = json!(timestamp);
            row["harness"] = json!(harness);
            self.at.insert(id, self.rows.len());
            self.rows.push(row);
        }
    }

    /// The rows of the LIVE agents' current harness runs.
    fn live_rows(&self, live: &[String]) -> Vec<Value> {
        self.rows
            .iter()
            .filter(|row| {
                let agent = row["agent"].as_str().unwrap_or_default();
                let start = self.starts.get(agent).copied().unwrap_or_default();

                live.iter().any(|name| name == agent) && row["at"].as_u64().unwrap_or_default() >= start
            })
            .cloned()
            .collect()
    }
}

/// The watch rows of thread ID's LIVE agents, from its event log: the new events read, the
/// rows of a harness run before the agent's last one left out.
pub(crate) fn rows(id: &str, live: &[String]) -> Vec<Value> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Scan>>> = OnceLock::new();

    let path = store::events_path(id);

    let Ok(meta) = std::fs::metadata(&path) else {
        return Vec::new();
    };

    let Ok(mut cache) = CACHE.get_or_init(Default::default).lock() else {
        return Vec::new();
    };

    let scan = cache.entry(path).or_insert_with(|| Scan::new(id, meta.ino()));

    if scan.file != meta.ino() || scan.tail.offset() > meta.len() {
        *scan = Scan::new(id, meta.ino());
    }

    for event in scan.tail.read() {
        scan.record(event);
    }

    scan.live_rows(live)
}

#[cfg(test)]
#[path = "monitor_scan_tests.rs"]
mod tests;
