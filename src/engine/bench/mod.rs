//! Benchmarks: codehead measures the branch against its base, the agent's word counts for 0.
//!
//! - discovery, 0 config: `cargo bench` / criterion, `go test -bench`, pytest-benchmark, vitest /
//!   tinybench `bench`, `hyperfine` lines in a justfile / Makefile, k6 / oha for HTTP. The lead
//!   confirms them once into `.codehead/bench.toml` (git-tracked): `thread` op `bench`.
//! - when: a changed file matches a bench's `paths`, the classifier marks a group perf-relevant,
//!   the thread runs the performance sequence, `B` in the changes view; before ship always, for the
//!   benches the change matches. Automatic runs only when every agent of the thread is idle.
//! - how: 2 bench worktrees (base, branch snapshot), both built; hyperfine in rounds that swap the
//!   order (base, branch · branch, base …) so drift hits both; `--export-json`. Lowest priority,
//!   1 measurement per machine at a time, never while a build runs on the machine.
//! - base cache: key = base commit + bench + machine fingerprint (CPU, kernel, governor). A hit
//!   skips the base checkout and build; main moves → the base is built once, for every thread.
//!   It holds the build, never base samples: a verdict compares only samples of 1 interleaved
//!   measurement (samples of another session differ by drift, thermals, load). Planned with
//!   `bench_host`: the cached samples as a drift alarm (fresh base off by > 2σ → machine
//!   unstable).
//! - verdict: a regression only beyond the noise (default > 3 % and outside both stddevs). The
//!   ledger row `bench ✓ parse_large −4.1 % ±0.8`; the PR body table; the ship gate.
//! - missing bench: a perf-relevant change with 0 matching bench → the lead proposes one (owner
//!   gate), as its own first commit (the stack's bottom layer).

use serde::{Deserialize, Serialize};

mod checkout;
mod config;
mod discovery;
mod discovery_node;
mod glob;
mod machine;
mod measure;
mod notes;
mod trigger;
mod verdict;

pub(crate) use checkout::branch_checkouts;
pub(crate) use config::{Bench, Config};
pub(crate) use notes::{confirm, nudge};
pub(crate) use trigger::{after_turn, due, gate_items, request};
pub(crate) use verdict::{Outcome, pr_rows};

/// What a bench measures. Lower is better for each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Metric {
    /// Wall time per run (hyperfine).
    #[default]
    Time,
    /// Max. resident memory per run (hyperfine's `memory_usage_byte`).
    Memory,
    /// The last number the command prints (bytes of a binary, a bundle): 1 run per side.
    Size,
}

impl Metric {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Metric::Time => "time",
            Metric::Memory => "memory",
            Metric::Size => "size",
        }
    }
}
