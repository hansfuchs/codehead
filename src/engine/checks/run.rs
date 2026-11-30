//! 1 check command: `sh -c` in the checkout at the lowest CPU and IO priority, stdout + stderr
//! together, killed (its whole process group) after its timeout.

use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use regex::Regex;

use super::Marker;

/// Max. bytes of output kept per command (counts and markers read it all, line by line).
const OUTPUT_MAX: usize = 2 * 1024 * 1024;

/// Max. markers per command: a broken build names every file.
const MARKERS_MAX: usize = 200;

/// The file a check's tests append 1 line per skipped test to (why): a skip passes in the
/// runner's counts, the ledger names it (`skip_unsandboxed`).
pub(crate) const SKIPS_ENV: &str = "CODEHEAD_SKIPS";

/// Max. skip lines kept per command.
const SKIPS_MAX: usize = 50;

/// Max. bytes of the skip file read, max. chars kept per skip line.
const SKIPS_BYTES: u64 = 64 * 1024;
const SKIP_CHARS: usize = 200;

#[derive(Debug, Default)]
pub(crate) struct Output {
    /// None: killed (timeout, signal) or never started.
    pub exit: Option<i32>,
    pub text: String,
    pub seconds: f64,
    pub timed_out: bool,
    /// Tests that skipped themselves: why, 1 line each (`SKIPS_ENV`), at most `SKIPS_MAX`.
    pub skips: Vec<String>,
    /// Every skip line of the file (`skips` keeps the first `SKIPS_MAX`).
    pub skipped: u64,
}

impl Output {
    pub(crate) fn passed(&self) -> bool {
        self.exit == Some(0)
    }
}

/// LINE in DIR via `sh -c`, at most TIMEOUT. Err: it did not start.
pub(crate) fn shell(dir: &Path, line: &str, timeout: Duration) -> Result<Output, String> {
    let skips = skips_dir()?;
    let mut command = low_priority_in(dir, &[dir.to_path_buf(), skips.clone()], "sh");

    command.arg("-c").arg(line).env(SKIPS_ENV, skips.join("skips"));

    let output = collect_command(command, line, timeout).map(|output| {
        let (kept, skipped) = read_skips(&skips);

        Output {
            skips: kept,
            skipped,
            ..output
        }
    });

    let _ = std::fs::remove_dir_all(&skips);

    output
}

/// A new dir of its own per check command, writable in the sandbox, for `SKIPS_ENV`. `/tmp` is
/// the agents' too: a random name, made new (a planted dir or symlink there: Err), owner only.
fn skips_dir() -> Result<std::path::PathBuf, String> {
    use std::os::unix::fs::DirBuilderExt;

    // temp dir: the check's sandbox writes it, the run dir stays hidden from it; a random name,
    // made new (0 planted dir taken)
    let dir = std::env::temp_dir().join(format!("codehead-skips-{}", crate::engine::new_id()));

    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .map_err(|error| format!("{}: {error}", dir.display()))?;

    Ok(dir)
}

/// The skip lines of the check's skip file in DIR (0 file: 0 skip): the first `SKIPS_MAX`, and
/// how many there were. A regular file only: the check wrote it, a symlink never reads.
fn read_skips(dir: &Path) -> (Vec<String>, u64) {
    let bytes = crate::infra::agent_files::read_capped(dir, "skips", SKIPS_BYTES).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let skipped = lines.clone().count() as u64;

    let kept = lines
        .take(SKIPS_MAX)
        .map(|line| line.chars().take(SKIP_CHARS).collect())
        .collect();

    (kept, skipped)
}

/// PROGRAM in DIR at the lowest priority (`nice -n 19`, + `ionice -c 3` on Linux), in the OS
/// sandbox when on: a check runs the branch's code, the agent wrote it.
pub(crate) fn low_priority(dir: &Path, program: &str) -> Command {
    low_priority_in(dir, std::slice::from_ref(&dir.to_path_buf()), program)
}

/// `low_priority` in DIR, writing only in WRITES (`sandbox::for_checks`).
pub(crate) fn low_priority_in(dir: &Path, writes: &[std::path::PathBuf], program: &str) -> Command {
    sandboxed(dir, writes, program, true)
}

/// PROGRAM in DIR at normal priority, in the OS sandbox when on: a check the owner waits on.
pub(crate) fn foreground(dir: &Path, program: &str) -> Command {
    sandboxed(dir, std::slice::from_ref(&dir.to_path_buf()), program, false)
}

/// PROGRAM in DIR in the checks' sandbox, writing only in WRITES. LOW: behind `nice -n 19` (+
/// `ionice -c 3`).
fn sandboxed(dir: &Path, writes: &[std::path::PathBuf], program: &str, low: bool) -> Command {
    let first = if low { "nice" } else { program };

    let mut command = match crate::engine::sandbox::for_checks(dir, writes) {
        Ok(Some((backend, policy))) => {
            crate::infra::sandbox::command(&backend, &policy, first, dir, &crate::engine::build::agent_exe())
        }
        Ok(None) => Command::new(first),
        // the sandbox is on, but 0 here: the check fails with why, never runs outside
        Err(why) => {
            let mut refused = Command::new("sh");

            refused
                .arg("-c")
                .arg("echo \"codehead: 0 OS sandbox for checks: $1\" >&2; exit 125")
                .arg("refused")
                .arg(why);
            refused.current_dir(dir).stdin(Stdio::null());
            return refused;
        }
    };

    if low {
        command.args(["-n", "19"]);

        if ionice() {
            command.args(["ionice", "-c", "3"]);
        }

        command.arg(program);
    }

    command
        .current_dir(dir)
        .env("CI", "1")
        .env("NO_COLOR", "1")
        .env("CARGO_TERM_COLOR", "never")
        .stdin(Stdio::null());

    command
}

fn ionice() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();

    *FOUND.get_or_init(|| crate::infra::paths::on_path("ionice"))
}

pub(crate) fn collect_command(command: Command, name: &str, timeout: Duration) -> Result<Output, String> {
    let started = Instant::now();

    let (exit, timed_out, text) = crate::infra::process::run_lines(command, timeout, |reader| {
        // its end: the summary lines and the failures
        crate::infra::process::tail_lines(reader, OUTPUT_MAX, |_| {})
    })
    .map_err(|error| format!("{name}: {error}"))?;

    Ok(Output {
        exit,
        text,
        seconds: started.elapsed().as_secs_f64(),
        timed_out,
        skips: Vec::new(),
        skipped: 0,
    })
}

/// Tests passed and failed in a test run's TEXT, summed over every summary line (cargo prints
/// 1 per test binary). None: 0 summary line (the runner prints 0 counts).
pub(crate) fn counts(text: &str) -> (Option<u64>, Option<u64>) {
    static PASSED: OnceLock<Regex> = OnceLock::new();
    static FAILED: OnceLock<Regex> = OnceLock::new();

    let passed = PASSED.get_or_init(|| Regex::new(r"\b(\d+) passed\b").expect("valid regex"));
    let failed = FAILED.get_or_init(|| Regex::new(r"\b(\d+) failed\b").expect("valid regex"));

    let sum = |regex: &Regex| {
        regex
            .captures_iter(text)
            .filter_map(|captures| captures[1].parse::<u64>().ok())
            .reduce(|total, count| total + count)
    };

    (sum(passed), sum(failed))
}

/// `path:line` mentions in TEXT of a file in CHANGED: each with the last `error` / `warning`
/// line above it (cargo prints the message first, the `--> path:line` after).
pub(crate) fn markers(text: &str, changed: &[String]) -> Vec<Marker> {
    static MENTION: OnceLock<Regex> = OnceLock::new();

    let mention = MENTION.get_or_init(|| Regex::new(r"([\w./@+-]+\.\w+):(\d+)").expect("valid regex"));
    let mut found: Vec<Marker> = Vec::new();
    let mut message = String::new();

    for line in text.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_lowercase();

        if lower.contains("error") || lower.contains("warning") || lower.contains("failed") {
            message = trimmed.chars().take(200).collect();
        }

        mentions(mention, trimmed, &message, changed, &mut found);
    }

    found
}

/// The markers of 1 output LINE (MESSAGE: the last error line above it) into FOUND.
fn mentions(mention: &Regex, line: &str, message: &str, changed: &[String], found: &mut Vec<Marker>) {
    for captures in mention.captures_iter(line) {
        let path = captures[1].trim_start_matches("./");

        let Ok(number) = captures[2].parse::<u32>() else {
            continue;
        };

        if !changed.iter().any(|file| file == path) || found.len() >= MARKERS_MAX {
            continue;
        }

        let text = if message.is_empty() {
            line.chars().take(200).collect()
        } else {
            message.to_string()
        };

        let marker = Marker {
            path: path.to_string(),
            line: number,
            text,
        };

        if !found.contains(&marker) {
            found.push(marker);
        }
    }
}

#[cfg(test)]
#[path = "checks_run_tests.rs"]
mod tests;
