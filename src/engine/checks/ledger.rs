//! `threads/<id>/ledger.json`: what codehead ran on the thread's branch and base, with exit
//! codes and numbers. The host writes it, the views read it.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::Kind;

/// How a check ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum State {
    Pass,
    Fail,
    /// It did not run: its tool is missing, 0 lockfile changed, … (the note says why).
    #[default]
    Skip,
}

/// A finding at a line of a changed file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Marker {
    pub path: String,
    pub line: u32,
    pub text: String,
}

/// 1 check's result.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Run {
    pub kind: Kind,
    pub command: String,
    pub state: State,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit: Option<i32>,
    /// Tests passed / failed; secrets or new vulnerabilities found (failed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passed: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<u64>,
    #[serde(default)]
    pub seconds: f64,
    /// The failures of its output (`ship::digest`), empty on a pass.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub digest: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<Marker>,
    /// Why it was skipped, or a short fact (`timeout after 30 min`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// What the result depends on beyond the tree (deps: the lockfiles' hash): equal = reused.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub key: String,
    /// Tests that skipped themselves, why (`run::SKIPS_ENV`): they count as passed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skips: Vec<String>,
    /// Every skip line (`skips` keeps the first 50).
    #[serde(default)]
    pub skipped: u64,
    /// What a red run found, in the formats codehead knows (`outcome::causes`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub causes: Vec<crate::domain::outcome::causes::Cause>,
}

impl Run {
    pub(crate) fn skipped(kind: Kind, note: impl Into<String>) -> Self {
        Self {
            kind,
            note: note.into(),
            ..Self::default()
        }
    }

    /// `tests ✓ 412`, `lint ✗`, `secrets –`.
    pub(crate) fn badge(&self) -> String {
        let mark = match self.state {
            State::Pass => "✓",
            State::Fail => "✗",
            State::Skip => "–",
        };

        let count = match (self.kind, self.state, self.passed, self.failed) {
            (Kind::Test, State::Fail, Some(passed), Some(failed)) => format!(" {failed}/{}", passed + failed),
            (Kind::Test, _, Some(passed), _) => format!(" {passed}"),
            (Kind::Secrets | Kind::Deps, State::Fail, _, Some(failed)) => format!(" {failed}"),
            _ => String::new(),
        };

        let skips = match self.skips.first() {
            Some(why) => format!(" ({} skipped: {why})", self.skipped.max(self.skips.len() as u64)),
            None => String::new(),
        };

        format!("{} {mark}{count}{skips}", self.kind.label())
    }
}

/// The base's results (only repo commands: the scanners look at the branch's own lines).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct BaseRuns {
    pub commit: String,
    pub runs: Vec<Run>,
}

/// An override of the ship gate: what was red, who shipped anyway.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Override {
    pub at: u64,
    pub by: String,
    /// The worktree tree it was given for: a later change needs a new one.
    pub tree: String,
    pub items: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Ledger {
    /// The worktree tree the branch runs checked (`edits::tree`).
    #[serde(default)]
    pub tree: String,
    /// Unix ms of the last branch run's end.
    #[serde(default)]
    pub at: u64,
    /// The pid of the host that runs checks now (0: none).
    #[serde(default)]
    pub running: u32,
    /// 0 `checks.toml` at the last run: only the scanners ran.
    #[serde(default)]
    pub unconfirmed: bool,
    /// `checks.toml` did not parse: the error.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub config_error: String,
    #[serde(default)]
    pub runs: Vec<Run>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<BaseRuns>,
    /// The branch's test files on the base's code (`base::repro`): Fail there, Pass on the branch
    /// → the tests reproduce what the branch fixes. Its `key`: the base commit and those files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repro: Option<Run>,
    /// Source files changed, 0 test file changed (guardrail 4): the changed source files.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub untested: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overrides: Vec<Override>,
    /// The tree whose red checks the agents got as a note.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub told: String,
    /// The lead got the candidates for `checks.toml` once.
    #[serde(default)]
    pub asked: bool,
    /// The benches' last results, 1 per bench (`engine::bench`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub benches: Vec<crate::engine::bench::Outcome>,
    /// The pid of the process that runs benches now (0: none).
    #[serde(default)]
    pub bench_running: u32,
    /// The lead got the bench candidates (or the ask for a missing bench) once.
    #[serde(default)]
    pub bench_asked: bool,
    /// The tree whose bench regressions the lead got as a note.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub bench_told: String,
}

impl Ledger {
    /// A host still runs checks for it.
    pub(crate) fn is_running(&self) -> bool {
        alive(self.running)
    }

    pub(crate) fn run(&self, kind: Kind) -> Option<&Run> {
        self.runs.iter().find(|run| run.kind == kind)
    }

    pub(crate) fn base_run(&self, kind: Kind) -> Option<&Run> {
        self.base.as_ref()?.runs.iter().find(|run| run.kind == kind)
    }

    /// A process still runs benches for it.
    pub(crate) fn bench_is_running(&self) -> bool {
        alive(self.bench_running)
    }

    pub(crate) fn bench(&self, name: &str) -> Option<&crate::engine::bench::Outcome> {
        self.benches.iter().find(|outcome| outcome.name == name)
    }

    pub(crate) fn red(&self) -> Vec<&Run> {
        self.runs.iter().filter(|run| run.state == State::Fail).collect()
    }

    /// The ledger row: `tests ✓ 412 (+3) · lint ✓ · types – · secrets ✓ · deps –`.
    pub(crate) fn row(&self) -> String {
        let running = if self.runs.is_empty() {
            "checks run…"
        } else {
            "run…"
        };

        let mut parts: Vec<String> = self.runs.iter().map(|run| self.badge_with_delta(run)).collect();

        if self.is_running() {
            parts.push(running.into());
        }

        parts.extend(self.repro_badge());
        parts.extend(self.benches.iter().map(crate::engine::bench::Outcome::badge));

        if self.bench_is_running() {
            parts.push("bench…".into());
        }

        parts.join(" · ")
    }

    /// `repro ✓` (the branch's tests fail on the base), `repro ✗ (pass on base)`, `repro ?` (red
    /// with 0 failed test counted: they did not build there); 0 run: None.
    fn repro_badge(&self) -> Option<String> {
        let repro = self.repro.as_ref()?;

        match (repro.state, repro.failed) {
            (State::Fail, Some(failed)) if failed > 0 => Some("repro ✓".into()),
            (State::Fail, _) => Some("repro ? (0 test ran on base)".into()),
            (State::Pass, _) => Some("repro ✗ (pass on base)".into()),
            (State::Skip, _) => None,
        }
    }

    fn badge_with_delta(&self, run: &Run) -> String {
        let badge = run.badge();
        let base = self.base_run(run.kind);

        match (run.kind, run.passed, base.and_then(|base| base.passed)) {
            (Kind::Test, Some(now), Some(before)) if now != before => {
                format!("{badge} ({:+})", i128::from(now) - i128::from(before))
            }
            _ if run.state == State::Fail && base.is_some_and(|base| base.state == State::Fail) => {
                format!("{badge} (base ✗ too)")
            }
            _ => badge,
        }
    }

    /// Markers of PATH, every check.
    pub(crate) fn markers(&self, path: &str) -> Vec<&Marker> {
        self.runs
            .iter()
            .flat_map(|run| run.markers.iter())
            .filter(|marker| marker.path == path)
            .collect()
    }
}

/// Process PID exists (0: never).
pub(crate) fn alive(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };

    // SAFETY: kill(2) with signal 0 only checks the pid exists.
    pid != 0 && unsafe { libc::kill(pid, 0) } == 0
}

pub(crate) fn path(id: &str) -> PathBuf {
    crate::engine::store::thread_dir(id).join("ledger.json")
}

pub(crate) fn load(id: &str) -> Option<Ledger> {
    // host file: the thread dir, 0 agent writes there
    std::fs::read(path(id))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
}

/// The ledger file's mtime: the views read it again only when it moved.
pub(crate) fn stamp(id: &str) -> Option<std::time::SystemTime> {
    std::fs::metadata(path(id)).and_then(|meta| meta.modified()).ok()
}

/// Read, change, write ID's ledger under its lock (host and view both write it).
pub(crate) fn update<T>(id: &str, change: impl FnOnce(&mut Ledger) -> T) -> T {
    let file = path(id);

    // 0 lock (a read-only data dir): the write may race, the ledger stays readable
    let held = crate::engine::lock(&file.with_extension("lock"), true).ok();
    let mut ledger: Ledger = crate::engine::read_record(&file);
    let result = change(&mut ledger);

    save(&file, &ledger);
    drop(held);

    result
}

fn save(file: &Path, ledger: &Ledger) {
    if let Ok(bytes) = serde_json::to_vec_pretty(ledger) {
        let _ = crate::engine::write_atomic(file, &bytes);
    }

    crate::infra::bus::changed();
}

#[cfg(test)]
#[path = "checks_ledger_tests.rs"]
mod tests;
