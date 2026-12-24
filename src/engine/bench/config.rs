//! `.codehead/bench.toml`: the benches the lead confirmed. 0 `[bench.*]` table: confirmed as none, never asked again.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::Metric;

/// 1 named bench.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct Bench {
    /// What hyperfine runs, in the checkout's root.
    pub cmd: String,
    /// What runs once per checkout before the measurement ("": 0 build).
    #[serde(default)]
    pub build: String,
    /// A changed file that matches one of these makes the bench due. Empty: no file change does.
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default)]
    pub metric: Metric,
    /// Runs per side (0: the file's `runs`).
    #[serde(default, skip_serializing_if = "crate::domain::serialization::is_default")]
    pub runs: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Config {
    /// Where benches run: "" = here; `ssh:<host>` = a quiet box (not wired yet: runs here, the ledger says so).
    #[serde(default)]
    pub bench_host: String,
    /// Percent the branch may be slower before it counts (and it must be outside both stddevs).
    #[serde(default = "default_threshold")]
    pub threshold: f64,
    /// Runs per side and bench, split in rounds that swap the order.
    #[serde(default = "default_runs")]
    pub runs: u32,
    /// Minutes 1 build or 1 measurement may take; then it is killed and the bench is skipped.
    #[serde(default = "default_timeout")]
    pub timeout: u64,
    #[serde(default)]
    pub bench: BTreeMap<String, Bench>,
}

fn default_threshold() -> f64 {
    3.0
}

fn default_runs() -> u32 {
    15
}

fn default_timeout() -> u64 {
    30
}

impl Default for Config {
    fn default() -> Self {
        Self {
            bench_host: String::new(),
            threshold: default_threshold(),
            runs: default_runs(),
            timeout: default_timeout(),
            bench: BTreeMap::new(),
        }
    }
}

impl Config {
    /// Runs per side of BENCH (at least 2: a stddev needs 2).
    pub(crate) fn runs_of(&self, bench: &Bench) -> u32 {
        let runs = if bench.runs == 0 { self.runs } else { bench.runs };

        runs.max(2)
    }

    /// The remote host of `bench_host = "ssh:<host>"` (None: here).
    pub(crate) fn remote_host(&self) -> Option<&str> {
        self.bench_host
            .trim()
            .strip_prefix("ssh:")
            .map(str::trim)
            .filter(|host| !host.is_empty())
    }
}

pub(crate) fn path(dir: &Path) -> PathBuf {
    dir.join(".codehead").join("bench.toml")
}

/// DIR's confirmed benches. None: 0 file (never confirmed). Err: the file does not parse.
pub(crate) fn load(dir: &Path) -> Option<Result<Config, String>> {
    let text = crate::infra::agent_files::read_text(dir, ".codehead/bench.toml")?;

    Some(parse(&text).map_err(|error| format!("{}: {error}", path(dir).display())))
}

pub(crate) fn parse(text: &str) -> Result<Config, String> {
    let config: Config = toml::from_str(text).map_err(|error| error.to_string())?;
    if let Some((name, _)) = config.bench.iter().find(|(_, bench)| bench.cmd.trim().is_empty()) {
        return Err(format!("bench.{name}: 0 cmd"));
    }

    Ok(config)
}

/// CONFIG into DIR's `bench.toml` (the folder made if missing).
pub(crate) fn save(dir: &Path, config: &Config) -> Result<(), String> {
    crate::engine::write_atomic(&path(dir), render(config).as_bytes()).map_err(|error| format!("bench.toml: {error}"))
}

pub(crate) fn render(config: &Config) -> String {
    let mut text = String::from(
        "# codehead runs these base vs branch (hyperfine) when a changed file matches `paths`, the\n\
         # classifier marks a change perf-relevant, on `B` in the changes view, and before ship.\n\
         # A regression: slower by more than `threshold` % and outside both stddevs.\n",
    );

    let _ = writeln!(
        text,
        "bench_host = {} # \"ssh:<host>\": a quiet box",
        quoted(&config.bench_host)
    );
    let _ = writeln!(text, "threshold = {:?} # percent", config.threshold);
    let _ = writeln!(text, "runs = {} # per side", config.runs);
    let _ = writeln!(text, "timeout = {} # minutes per build or measurement", config.timeout);

    for (name, bench) in &config.bench {
        let paths: Vec<String> = bench.paths.iter().map(|pattern| quoted(pattern)).collect();
        let _ = write!(
            text,
            "\n[bench.{}]\ncmd = {}\nbuild = {}\npaths = [{}]\nmetric = {} # time · memory · size\n",
            key(name),
            quoted(&bench.cmd),
            quoted(&bench.build),
            paths.join(", "),
            quoted(bench.metric.key())
        );

        if bench.runs > 0 {
            let _ = writeln!(text, "runs = {}", bench.runs);
        }
    }

    text
}

/// NAME as a TOML key: bare where TOML allows it.
fn key(name: &str) -> String {
    let bare = |letter: char| letter.is_ascii_alphanumeric() || "-_".contains(letter);

    if !name.is_empty() && name.chars().all(bare) {
        name.to_string()
    } else {
        quoted(name)
    }
}

fn quoted(text: &str) -> String {
    toml::Value::String(text.to_string()).to_string()
}

/// A bench name for `[bench.<name>]`: lower-case letters, digits, `_` (others → `_`).
pub(crate) fn slug(text: &str) -> String {
    let mut name: String = text
        .trim()
        .chars()
        .map(|letter| {
            if letter.is_ascii_alphanumeric() {
                letter.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();

    while name.contains("__") {
        name = name.replace("__", "_");
    }

    let name = name.trim_matches('_').to_string();

    if name.is_empty() { "bench".into() } else { name }
}

#[cfg(test)]
#[path = "bench_config_tests.rs"]
mod tests;
