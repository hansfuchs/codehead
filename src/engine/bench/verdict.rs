//! The verdict of 1 bench: base vs branch samples → a regression only beyond the noise. The
//! ledger entry, its badge, the PR body's table.

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use super::Metric;
use crate::engine::checks::{Ledger, State};

/// Mean and sample stddev of a side's samples.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Stats {
    pub mean: f64,
    pub stddev: f64,
    pub count: usize,
}

impl Stats {
    pub(crate) fn of(samples: &[f64]) -> Self {
        let count = samples.len();

        if count == 0 {
            return Self::default();
        }

        let mean = samples.iter().sum::<f64>() / count as f64;
        let squares: f64 = samples.iter().map(|sample| (sample - mean).powi(2)).sum();

        let stddev = if count > 1 {
            (squares / (count - 1) as f64).sqrt()
        } else {
            0.0
        };

        Self { mean, stddev, count }
    }
}

/// 1 bench's result in the ledger.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Outcome {
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub metric: Metric,
    pub state: State,
    /// The worktree tree it measured (`edits::tree`).
    #[serde(default)]
    pub tree: String,
    /// The base commit it measured against.
    #[serde(default)]
    pub base_commit: String,
    #[serde(default)]
    pub base: Stats,
    #[serde(default)]
    pub branch: Stats,
    /// (branch − base) / base, percent: + = slower / bigger.
    #[serde(default)]
    pub delta: f64,
    /// The larger stddev, percent of the base mean.
    #[serde(default)]
    pub noise: f64,
    #[serde(default)]
    pub at: u64,
    /// Why it was skipped, or a fact (`ran here: bench_host ssh:box not wired yet`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

impl Outcome {
    pub(crate) fn skipped(name: &str, command: &str, tree: &str, note: impl Into<String>) -> Self {
        Self {
            name: name.to_string(),
            command: command.to_string(),
            tree: tree.to_string(),
            at: crate::engine::now_ms(),
            note: note.into(),
            ..Self::default()
        }
    }

    /// `bench ✓ parse_large −4.1 % ±0.8`, `bench ✗ parse_large +7.0 % ±0.9`, `bench – x`.
    pub(crate) fn badge(&self) -> String {
        match self.state {
            State::Skip => format!("bench – {}", self.name),
            State::Pass => format!("bench ✓ {} {}", self.name, self.change()),
            State::Fail => format!("bench ✗ {} {}", self.name, self.change()),
        }
    }

    /// `−4.1 % ±0.8`.
    pub(crate) fn change(&self) -> String {
        let sign = if self.delta < 0.0 { '−' } else { '+' };

        format!("{sign}{:.1} % ±{:.1}", self.delta.abs(), self.noise)
    }
}

/// The verdict of BASE vs BRANCH samples: a regression only when the branch is worse by more
/// than THRESHOLD percent and its mean − stddev lies above the base's mean + stddev.
pub(crate) fn judge(base: &[f64], branch: &[f64], threshold: f64) -> (State, Stats, Stats, f64, f64) {
    let before = Stats::of(base);
    let after = Stats::of(branch);

    if before.count == 0 || after.count == 0 || before.mean <= 0.0 {
        return (State::Skip, before, after, 0.0, 0.0);
    }

    let delta = (after.mean - before.mean) / before.mean * 100.0;
    let noise = before.stddev.max(after.stddev) / before.mean * 100.0;
    let outside = after.mean - after.stddev > before.mean + before.stddev;

    let state = if delta > threshold && outside {
        State::Fail
    } else {
        State::Pass
    };

    (state, before, after, delta, noise)
}

/// VALUE of METRIC for a human: `12.3 ms`, `48.0 MiB`, `1.2 MiB`.
pub(crate) fn human(metric: Metric, value: f64) -> String {
    match metric {
        Metric::Time if value < 1.0 => format!("{:.1} ms", value * 1000.0),
        Metric::Time => format!("{value:.2} s"),
        Metric::Memory | Metric::Size if value >= 1024.0 * 1024.0 => {
            format!("{:.1} MiB", value / 1024.0 / 1024.0)
        }
        Metric::Memory | Metric::Size if value >= 1024.0 => format!("{:.1} KiB", value / 1024.0),
        Metric::Memory | Metric::Size => format!("{value:.0} B"),
    }
}

/// `12.3 ms ±0.4 ms`, `–`: 0 samples.
fn side_cell(metric: Metric, stats: &Stats) -> String {
    if stats.count == 0 {
        return "–".to_string();
    }

    format!("{} ±{}", human(metric, stats.mean), human(metric, stats.stddev))
}

/// The PR body's bench table of LEDGER (empty: 0 bench ran).
pub(crate) fn pr_rows(ledger: &Ledger) -> String {
    if ledger.benches.is_empty() {
        return String::new();
    }

    let mut text = String::from(
        "\n### Benchmarks (codehead ran these, base vs branch, interleaved)\n\n| bench | base | branch | change | verdict |\n| --- | --- | --- | --- | --- |\n",
    );

    for outcome in &ledger.benches {
        let verdict = match outcome.state {
            State::Pass => "✓ within noise or better".to_string(),
            State::Fail => "✗ regression".to_string(),
            State::Skip => format!("– {}", outcome.note),
        };

        let side = |stats: &Stats| side_cell(outcome.metric, stats);

        let change = if outcome.state == State::Skip {
            "–".to_string()
        } else {
            outcome.change()
        };

        let _ = writeln!(
            text,
            "| `{}` {} | {} | {} | {change} | {verdict} |",
            outcome.name,
            outcome.metric.key(),
            side(&outcome.base),
            side(&outcome.branch),
        );
    }

    text
}

#[cfg(test)]
#[path = "bench_verdict_tests.rs"]
mod tests;
