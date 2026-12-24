//! What the lead reads of the benches: it rides along with a message already on its way, 0 extra turns.

use std::fmt::Write as _;
use std::path::Path;

use serde_json::Value;

use super::discovery::discover;
use super::{Bench, Config, Metric, config, due};
use crate::engine::checks::{self, State};

/// The lead's next note about the benches of thread ID in DIR, if any (each kind once).
pub(crate) fn nudge(id: &str, dir: &Path) -> Option<String> {
    let ledger = checks::load(id).unwrap_or_default();
    if let Some(note) = regression_note(id, &ledger) {
        return Some(note);
    }

    if ledger.bench_asked {
        return None;
    }

    let found = due(id, dir);

    let note = match &found.config {
        None => confirm_note(dir, &found.perf),
        Some(Ok(_)) if !found.perf.is_empty() && found.names.is_empty() => {
            Some(missing_note(&found.perf, &found.perf_files))
        }
        _ => None,
    }?;

    checks::ledger_update(id, |ledger| ledger.bench_asked = true);

    Some(note)
}

/// 0 `bench.toml`: the candidates (0 candidates and 0 perf-relevant change: 0 note).
fn confirm_note(dir: &Path, perf: &str) -> Option<String> {
    let candidates = discover(dir);
    if candidates.is_empty() && perf.is_empty() {
        return None;
    }

    let mut text = String::from(
        "[codehead bench] This repo has 0 `.codehead/bench.toml`: codehead runs the confirmed benches base vs branch (hyperfine, interleaved) when a change touches their `paths`, and before ship. Confirm once with the `thread` tool, op `bench`, `bench` = {\"<name>\": {\"cmd\": …, \"build\": …, \"paths\": [globs], \"metric\": \"time\" | \"memory\" | \"size\"}} ({} = this repo has 0 bench). `cmd` runs in the checkout's root; `build` once per checkout before it. Candidates found:\n",
    );

    if candidates.is_empty() {
        text.push_str("- 0 found.\n");
    }

    for candidate in &candidates {
        let note = if candidate.note.is_empty() {
            String::new()
        } else {
            format!(" ⚠ {}", candidate.note)
        };

        let _ = writeln!(
            text,
            "- {}: cmd `{}`, build `{}`, paths {:?} ({}){note}",
            candidate.name, candidate.bench.cmd, candidate.bench.build, candidate.bench.paths, candidate.source
        );
    }

    if !perf.is_empty() {
        let _ = writeln!(text, "This change is perf-relevant ({perf}): {}", missing_steps());
    }

    Some(text)
}

/// A perf-relevant change, 0 bench covers it.
fn missing_note(perf: &str, files: &[String]) -> String {
    let shown: Vec<&str> = files.iter().take(8).map(String::as_str).collect();

    format!(
        "[codehead bench] This change is perf-relevant ({perf}: {}), 0 bench of `.codehead/bench.toml` covers it. {}",
        shown.join(", "),
        missing_steps()
    )
}

fn missing_steps() -> &'static str {
    "Propose 1 bench for it to the owner first: what it measures, its cmd, its fixture (`@owner`, then wait for the yes: owner gate). After the yes: add it with `thread` op `bench`, and commit the bench (fixture, recipe, `bench.toml`) as its own first commit, before the change: the stack's bottom layer, so it measures main too."
}

/// A regression on thread ID's current tree the agents have not read yet.
fn regression_note(id: &str, ledger: &checks::Ledger) -> Option<String> {
    let mark = |outcome: &super::Outcome| format!("{} {}", outcome.name, outcome.tree);

    let red: Vec<_> = ledger
        .benches
        .iter()
        .filter(|outcome| outcome.state == State::Fail)
        .collect();

    let marks: Vec<String> = red.iter().map(|outcome| mark(outcome)).collect();

    let red: Vec<_> = red
        .into_iter()
        .filter(|outcome| !ledger.bench_told.lines().any(|told| told == mark(outcome)))
        .collect();
    if red.is_empty() {
        return None;
    }

    checks::ledger_update(id, |ledger| ledger.bench_told = marks.join("\n"));

    let mut text = String::from(
        "[codehead bench] Slower than the base beyond the noise (codehead measured, fix the cause or explain it to the owner):\n",
    );

    for outcome in red {
        let _ = writeln!(
            text,
            "- {} `{}`: base {} → branch {}",
            outcome.badge(),
            outcome.command,
            super::verdict::human(outcome.metric, outcome.base.mean),
            super::verdict::human(outcome.metric, outcome.branch.mean)
        );
    }

    Some(text)
}

/// The `thread` op `bench`: ARGS `bench` merges into `bench.toml` (null removes a name); without it, lists both.
pub(crate) fn confirm(dir: &Path, args: &Value) -> Result<String, String> {
    let Some(given) = args["bench"].as_object() else {
        let now = config::load(dir).map(|loaded| loaded.map(|config| config::render(&config)));
        let candidates: Vec<String> = discover(dir)
            .iter()
            .map(|candidate| format!("{}: `{}` ({})", candidate.name, candidate.bench.cmd, candidate.source))
            .collect();

        return Ok(format!("bench.toml now: {now:?}\ncandidates: {candidates:?}"));
    };

    let mut config = config::load(dir).unwrap_or_else(|| Ok(Config::default()))?;

    for (name, value) in given {
        let name = config::slug(name);

        if value.is_null() {
            config.bench.remove(&name);
            continue;
        }

        config.bench.insert(name.clone(), bench_of(&name, value)?);
    }

    if let Some(host) = args["bench_host"].as_str() {
        config.bench_host = host.trim().to_string();
    }

    if let Some(threshold) = args["threshold"].as_f64() {
        config.threshold = threshold.max(0.0);
    }

    config::save(dir, &config)?;

    Ok(format!(
        "{} written: {}. codehead runs them base vs branch when a change matches their paths, on `B`, before ship.",
        config::path(dir).display(),
        config.bench.keys().cloned().collect::<Vec<_>>().join(", ")
    ))
}

fn bench_of(name: &str, value: &Value) -> Result<Bench, String> {
    let text = |key: &str| value[key].as_str().unwrap_or_default().trim().to_string();
    let cmd = text("cmd");
    if cmd.is_empty() {
        return Err(format!("bench {name}: 0 cmd"));
    }

    let metric = match text("metric").as_str() {
        "" | "time" => Metric::Time,
        "memory" => Metric::Memory,
        "size" => Metric::Size,
        other => return Err(format!("bench {name}: metric {other}: time, memory or size")),
    };

    Ok(Bench {
        cmd,
        build: text("build"),
        paths: value["paths"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(String::from)
            .collect(),
        metric,
        runs: value["runs"].as_u64().map_or(0, |runs| runs.min(1000) as u32),
    })
}

#[cfg(test)]
#[path = "bench_notes_tests.rs"]
mod tests;
