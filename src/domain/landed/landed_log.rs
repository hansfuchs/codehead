//! What a thread's log (`events.jsonl`) says about its work: the files its agents' edit tools
//! wrote, the dirs their shell commands wrote in, each agent's last turn start and last `done`
//! report. The landed check of a thread on main reads it where codehead has 0 record of the
//! thread's files (`engine::edits`: the work dir only, 0 for a dir without git), and to tell new
//! work after a commit. Read once, then only the bytes a log grew by.

use std::collections::{BTreeSet, HashMap};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::engine::store::{Event, Kind};

/// A commit time has 1 s steps: a turn that starts in the commit's second came before it.
const COMMIT_STEP_MS: u64 = 1000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct LogRead {
    /// The files the edit tools wrote (absolute).
    files: BTreeSet<PathBuf>,
    /// The dirs and files shell commands wrote in (absolute): which files, 0 record.
    shell: BTreeSet<PathBuf>,
    /// Per agent: the start of its last turn, its last `done` report (unix ms, 0: none).
    agents: HashMap<String, (u64, u64)>,
    /// The bytes of the log read so far.
    read_to: u64,
}

impl LogRead {
    /// The files of the checkout with top dir TOP the thread's agents wrote, from TOP. None: a
    /// shell command wrote there and 0 edit tool did (which files: unknown).
    pub(super) fn own(&self, top: &Path) -> Option<BTreeSet<String>> {
        let files: BTreeSet<String> = self
            .files
            .iter()
            .filter_map(|path| path.strip_prefix(top).ok())
            .map(|path| path.to_string_lossy().into_owned())
            .collect();

        if files.is_empty() && self.shell.iter().any(|path| path.starts_with(top)) {
            return None;
        }

        Some(files)
    }

    /// An agent started a turn after the work landed at LANDED (unix ms) and did not report done
    /// since: new work, the thread is open again.
    pub(super) fn reopened(&self, landed: u64) -> bool {
        self.agents
            .values()
            .any(|(turn, done)| *turn > landed + COMMIT_STEP_MS && done < turn)
    }

    fn take(&mut self, event: Event) {
        let agent = event.agent.unwrap_or_default();

        match event.kind {
            Kind::TurnStart => self.agents.entry(agent).or_default().0 = event.ts,
            Kind::Status { state, .. } if state == "done" => self.agents.entry(agent).or_default().1 = event.ts,
            Kind::Tool { name, input, .. } => self.take_tool(&name, &input),
            _ => {}
        }
    }

    /// Tool call NAME with INPUT: the paths it wrote.
    fn take_tool(&mut self, name: &str, input: &serde_json::Value) {
        let paths = crate::engine::checkouts::edited(name, input);

        if name == "Bash" {
            self.shell.extend(paths);
        } else {
            self.files.extend(paths);
        }
    }

    /// Read what the log at PATH grew by. True: a change.
    fn grow(&mut self, path: &Path) -> bool {
        let len = std::fs::metadata(path).map_or(0, |meta| meta.len());

        // a shorter log: another one (a rewrite), read from its start
        if len < self.read_to {
            *self = LogRead::default();
        }

        if len == self.read_to {
            return false;
        }

        let before = self.clone();
        let text = read_from(path, self.read_to).unwrap_or_default();

        // a line without its `\n` yet waits
        let whole = text.rfind('\n').map_or(0, |end| end + 1);

        let events = text[..whole]
            .lines()
            .filter(|line| counts(line))
            .filter_map(|line| serde_json::from_str::<Event>(line).ok());

        for event in events {
            self.take(event);
        }

        self.read_to += whole as u64;

        (&self.files, &self.shell, &self.agents) != (&before.files, &before.shell, &before.agents)
    }
}

/// LINE is 1 of the events `take` reads (0 parse of the others: tool results, text).
fn counts(line: &str) -> bool {
    [r#""kind":"tool""#, r#""kind":"turn_start""#, r#""kind":"status""#]
        .iter()
        .any(|kind| line.contains(kind))
}

fn read_from(path: &Path, offset: u64) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();

    file.seek(SeekFrom::Start(offset)).ok()?;
    file.read_to_end(&mut bytes).ok()?;

    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The log reads of the worker, per thread.
#[derive(Default)]
pub(super) struct Logs {
    reads: HashMap<String, LogRead>,
}

impl Logs {
    /// The log of thread ID in dir THREADS, read up to now. True: it says more than at the last
    /// read.
    pub(super) fn grow(&mut self, threads: &Path, id: &str) -> bool {
        let path = threads.join(id).join("events.jsonl");

        self.reads.entry(id.to_string()).or_default().grow(&path)
    }

    /// The last read of thread ID's log (`grow` reads it).
    pub(super) fn of(&self, id: &str) -> LogRead {
        self.reads.get(id).cloned().unwrap_or_default()
    }

    pub(super) fn forget(&mut self, id: &str) {
        self.reads.remove(id);
    }
}

#[cfg(test)]
#[path = "landed_log_tests.rs"]
mod tests;
