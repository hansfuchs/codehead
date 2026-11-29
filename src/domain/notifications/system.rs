//! System notes: what the machine lacks, not a thread. A missing tool shows once in the
//! notifications (0 dialog, 0 install): the note says what codehead does without the tool, enter
//! copies the command that installs it, `x` dismisses it for as long as the tool stays missing.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use super::{Kind, Note, load_map, save_map};
use crate::infra::tools::{Machine, Need};

/// Where the first-seen times live: a note keeps its time (and its dismissal) across passes.
const FIRST_SEEN: &str = "system.json";

pub(super) struct Problem {
    pub key: String,
    pub title: String,
    pub text: String,
    /// The command that fixes it.
    pub command: String,
}

/// The machine's notes now. $`CODEHEAD_NO_TOOL_NOTES=1`: none; the tutorial's sandbox: none.
pub(super) fn notes() -> Vec<Note> {
    static MACHINE: OnceLock<Machine> = OnceLock::new();

    let off = std::env::var_os("CODEHEAD_NO_TOOL_NOTES").is_some_and(|flag| !flag.is_empty() && flag != "0");

    if off || crate::infra::tutorial::active().is_some() {
        return Vec::new();
    }

    // the probe first: `status` reads its result
    let _ = crate::infra::sandbox::backend();

    let sandbox = match crate::infra::sandbox::status(false) {
        Some(crate::infra::sandbox::Status::Missing(why)) => Some(why),
        _ => None,
    };

    let harnesses = crate::engine::harnesses::installed().len();
    let machine = MACHINE.get_or_init(Machine::this);

    stamp(problems(machine, harnesses, sandbox))
}

/// What MACHINE lacks: 1 problem per thing codehead needs (HARNESSES on PATH, the sandbox:
/// SANDBOX says why there is none), 1 for all optional tools (0 row per tool: 0 noise).
pub(super) fn problems(machine: &Machine, harnesses: usize, sandbox: Option<String>) -> Vec<Problem> {
    let mut out = Vec::new();
    let missing = machine.missing();

    if harnesses == 0 {
        out.push(Problem {
            key: "harness".into(),
            title: "0 harnesses".into(),
            text: "agents cannot run: install claude, codex, opencode, …".into(),
            command: "codehead setup".into(),
        });
    }

    if let Some(why) = sandbox {
        let command = crate::infra::tools::get("bwrap")
            .filter(|_| machine.linux)
            .map_or_else(|| "codehead tools".into(), |bwrap| machine.line(bwrap));

        out.push(Problem {
            key: "sandbox".into(),
            title: "0 sandbox".into(),
            text: format!("{why}: agents run unsandboxed"),
            command,
        });
    }

    for tool in missing.iter().filter(|tool| tool.need == Need::Required) {
        out.push(Problem {
            key: tool.name.into(),
            title: format!("{} missing", tool.name),
            text: tool.without.into(),
            command: machine.line(tool),
        });
    }

    let optional: Vec<&str> = missing
        .iter()
        .filter(|tool| tool.need == Need::Optional)
        .map(|tool| tool.name)
        .collect();

    if !optional.is_empty() {
        out.push(Problem {
            key: "optional".into(),
            title: format!("{} optional tools missing", optional.len()),
            text: optional.join(", "),
            command: "codehead tools".into(),
        });
    }

    out
}

/// PROBLEMS as notes, each with the time codehead saw it first (a fixed problem: its time goes,
/// so the same problem later is a new note).
fn stamp(problems: Vec<Problem>) -> Vec<Note> {
    let mut first: HashMap<String, u64> = load_map(FIRST_SEEN);
    let before = first.clone();
    let now = crate::engine::now_ms();

    first.retain(|key, _| problems.iter().any(|problem| &problem.key == key));

    let notes = problems
        .into_iter()
        .map(|problem| Note {
            thread: String::new(),
            title: problem.title,
            dir: PathBuf::new(),
            kind: Kind::System,
            agents: Vec::new(),
            ts: *first.entry(problem.key).or_insert(now),
            text: format!("{} → {}", problem.text, problem.command),
            comment: problem.command,
        })
        .collect();

    if first != before {
        save_map(FIRST_SEEN, &first);
    }

    notes
}

#[cfg(test)]
#[path = "notifications_system_tests.rs"]
mod tests;
