//! 1 check command: `sh -c` in the checkout at the lowest CPU and IO priority, stdout + stderr
//! together, killed (its whole process group) after its timeout.

use std::io::{BufRead, BufReader};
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

#[derive(Debug, Default)]
pub(crate) struct Output {
    /// None: killed (timeout, signal) or never started.
    pub exit: Option<i32>,
    pub text: String,
    pub seconds: f64,
    pub timed_out: bool,
}

impl Output {
    pub(crate) fn passed(&self) -> bool {
        self.exit == Some(0)
    }
}

/// LINE in DIR via `sh -c`, at most TIMEOUT. Err: it did not start.
pub(crate) fn shell(dir: &Path, line: &str, timeout: Duration) -> Result<Output, String> {
    let mut command = low_priority(dir, "sh");

    command.arg("-c").arg(line);
    collect_command(command, line, timeout)
}

/// PROGRAM in DIR at the lowest priority (`nice -n 19`, + `ionice -c 3` on Linux), in the OS
/// sandbox when on: a check runs the branch's code, the agent wrote it.
pub(crate) fn low_priority(dir: &Path, program: &str) -> Command {
    let mut command = match crate::engine::sandbox_policy::for_checks(dir) {
        Some((backend, policy)) => {
            crate::infra::sandbox::command(&backend, &policy, "nice", dir, &crate::engine::build::agent_exe())
        }
        None => Command::new("nice"),
    };

    command.args(["-n", "19"]);

    if ionice() {
        command.args(["ionice", "-c", "3"]);
    }

    command
        .arg(program)
        .current_dir(dir)
        .env("CI", "1")
        .env("NO_COLOR", "1")
        .env("CARGO_TERM_COLOR", "never")
        .stdin(Stdio::null());

    command
}

fn ionice() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();

    *FOUND.get_or_init(|| crate::engine::harnesses::on_path("ionice"))
}

pub(crate) fn collect_command(mut command: Command, name: &str, timeout: Duration) -> Result<Output, String> {
    use std::os::unix::process::CommandExt;

    let (reader, writer) = std::io::pipe().map_err(|error| format!("{name}: {error}"))?;
    let stderr = writer.try_clone().map_err(|error| format!("{name}: {error}"))?;
    let started = Instant::now();

    let mut child = command
        .stdout(writer)
        .stderr(stderr)
        .process_group(0)
        .spawn()
        .map_err(|error| format!("{name}: {error}"))?;

    // the pipe's write ends live in the child only: EOF once it and its children end
    drop(command);

    let lines = std::thread::spawn(move || read_capped(reader));
    let mut timed_out = false;

    let status = loop {
        if let Some(status) = child.try_wait().map_err(|error| format!("{name}: {error}"))? {
            break Some(status);
        }

        if started.elapsed() > timeout {
            kill_group(child.id());
            timed_out = true;
            break child.wait().ok();
        }

        std::thread::sleep(Duration::from_millis(100));
    };

    Ok(Output {
        exit: status.and_then(|status| status.code()).filter(|_| !timed_out),
        text: lines.join().unwrap_or_default(),
        seconds: started.elapsed().as_secs_f64(),
        timed_out,
    })
}

fn read_capped(reader: std::io::PipeReader) -> String {
    let mut text = String::new();

    for line in BufReader::new(reader).lines().map_while(Result::ok) {
        if text.len() < OUTPUT_MAX {
            text.push_str(&line);
            text.push('\n');
        }
    }

    text
}

fn kill_group(pid: u32) {
    let Ok(pid) = libc::pid_t::try_from(pid) else { return };

    // SAFETY: kill(2) with a negative pid signals the process group the child leads.
    unsafe { libc::kill(-pid, libc::SIGKILL) };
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
