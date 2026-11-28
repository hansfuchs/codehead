//! 1 measurement: hyperfine in rounds that swap the order (base, branch · branch, base …), each
//! round's `--export-json` read back; the samples of every round pooled per side.

use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use super::{Bench, Metric};

/// Max. rounds per measurement: more rounds = drift spread finer over both sides.
const ROUNDS_MAX: u32 = 5;

/// Base and branch samples of 1 measurement.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Samples {
    pub base: Vec<f64>,
    pub branch: Vec<f64>,
}

/// The 2 checkouts and where hyperfine runs (their common parent: the sandbox lets it write in
/// both).
pub(crate) struct Sides<'paths> {
    pub root: &'paths Path,
    pub base: &'paths Path,
    pub branch: &'paths Path,
}

/// Rounds and runs per round for RUNS per side: `(rounds, per round)`.
pub(crate) fn rounds(runs: u32) -> (u32, u32) {
    let rounds = runs.clamp(1, ROUNDS_MAX);

    (rounds, runs.div_ceil(rounds))
}

/// BENCH on both SIDES, RUNS per side, TIMEOUT per round.
pub(crate) fn measure(sides: &Sides, bench: &Bench, runs: u32, timeout: Duration) -> Result<Samples, String> {
    if bench.metric == Metric::Size {
        return Ok(Samples {
            base: vec![size(sides.base, &bench.cmd, timeout)?],
            branch: vec![size(sides.branch, &bench.cmd, timeout)?],
        });
    }

    let (count, per_round) = rounds(runs);
    let mut samples = Samples::default();

    for round in 0..count {
        let warmup = match (round, per_round) {
            (0, 1) => 1,
            (0, _) => 3,
            (_, 1) => 0,
            _ => 1,
        };

        let swapped = round % 2 == 1;
        let json = hyperfine(sides, &bench.cmd, per_round, warmup, swapped, timeout)?;
        let (base, branch) = parse_export(&json, bench.metric)?;

        samples.base.extend(base);
        samples.branch.extend(branch);
    }

    Ok(samples)
}

/// 1 hyperfine round: both commands named `base` / `branch`, SWAPPED: the branch first.
fn hyperfine(
    sides: &Sides,
    cmd: &str,
    runs: u32,
    warmup: u32,
    swapped: bool,
    timeout: Duration,
) -> Result<String, String> {
    // the bench writes its 2 sides and its export only: never the root's records or git
    let out = sides.root.join("out");
    let _ = std::fs::create_dir_all(&out);
    let export = out.join(format!("hyperfine-{}.json", std::process::id()));
    let base = format!("cd {} && {cmd}", quoted(sides.base));
    let branch = format!("cd {} && {cmd}", quoted(sides.branch));
    let mut named = [("base", base), ("branch", branch)];

    if swapped {
        named.reverse();
    }

    let writes = [sides.base.to_path_buf(), sides.branch.to_path_buf(), out];
    let mut command = crate::engine::checks::low_priority_in(sides.root, &writes, "hyperfine");

    command
        .args([
            "--shell",
            "sh",
            "--style",
            "none",
            "--runs",
            &runs.to_string(),
            "--warmup",
            &warmup.to_string(),
        ])
        .arg("--export-json")
        .arg(&export);

    for (name, _) in &named {
        command.args(["--command-name", name]);
    }

    command.args(named.iter().map(|(_, line)| line));

    let output = crate::engine::checks::collect_command(command, "hyperfine", timeout)?;

    if output.timed_out {
        return Err(format!("hyperfine: timeout after {} min", timeout.as_secs() / 60));
    }

    let json = std::fs::read_to_string(&export).unwrap_or_default();
    let _ = std::fs::remove_file(&export);

    if !output.passed() || json.is_empty() {
        let tail: String = crate::domain::ship::digest(&output.text).chars().take(300).collect();

        return Err(format!("hyperfine failed: {tail}"));
    }

    Ok(json)
}

/// The `base` and `branch` samples of 1 hyperfine export JSON: hyperfine 1.x (`command` = the
/// name, `times`, `memory_usage_byte`) and 2.x (`name`, `measurements[].time_wall_clock`,
/// `memory_peak_resident`).
pub(crate) fn parse_export(json: &str, metric: Metric) -> Result<(Vec<f64>, Vec<f64>), String> {
    let data: Value = serde_json::from_str(json).map_err(|error| format!("hyperfine json: {error}"))?;

    Ok((side(&data, "base", metric)?, side(&data, "branch", metric)?))
}

fn side(data: &Value, name: &str, metric: Metric) -> Result<Vec<f64>, String> {
    let result = data["results"]
        .as_array()
        .and_then(|results| {
            results
                .iter()
                .find(|result| result["name"] == name || result["command"] == name)
        })
        .ok_or_else(|| format!("hyperfine json: 0 result `{name}`"))?;

    let (old, new) = match metric {
        Metric::Memory => ("memory_usage_byte", "memory_peak_resident"),
        Metric::Time | Metric::Size => ("times", "time_wall_clock"),
    };

    let flat = result[old].as_array().into_iter().flatten().filter_map(Value::as_f64);
    let measured = result["measurements"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|measurement| measurement[new]["value"].as_f64());

    let samples: Vec<f64> = flat.chain(measured).collect();

    if samples.is_empty() {
        return Err(format!("hyperfine json: 0 `{new}` samples (memory: hyperfine ≥ 1.19)"));
    }

    Ok(samples)
}

/// Metric size: the last number CMD prints in WORKTREE.
fn size(worktree: &Path, cmd: &str, timeout: Duration) -> Result<f64, String> {
    let output = crate::engine::checks::shell(worktree, cmd, timeout)?;

    if !output.passed() {
        return Err(format!("`{cmd}` failed (exit {:?})", output.exit));
    }

    last_number(&output.text).ok_or_else(|| format!("`{cmd}` printed 0 number"))
}

pub(crate) fn last_number(text: &str) -> Option<f64> {
    text.split(|letter: char| !(letter.is_ascii_digit() || letter == '.'))
        .filter(|word| word.chars().any(|letter| letter.is_ascii_digit()))
        .filter_map(|word| word.trim_matches('.').parse::<f64>().ok())
        .next_back()
}

/// PATH in single quotes for `sh`.
fn quoted(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', r"'\''"))
}

#[cfg(test)]
#[path = "bench_measure_tests.rs"]
mod tests;
