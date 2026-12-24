//! Benchmarks: codehead measures the branch against its base itself, the agent's word counts for 0.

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
pub(crate) use trigger::{after_turn, due, gate_items, request, running};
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
