//! The machine a bench runs on: its fingerprint (a base result holds only on the same CPU,
//! kernel and governor), 1 measurement at a time, 0 measurement while a build runs.

use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Process names of compilers and linkers: one of them runs → a build runs on the machine.
const BUILDERS: [&str; 22] = [
    "rustc", "cc1", "cc1plus", "cc1obj", "clang", "clang++", "gcc", "g++", "ld", "ld.lld", "lld", "mold", "compile",
    "link", "tsc", "esbuild", "javac", "kotlinc", "swiftc", "ghc", "zig", "nvcc",
];

/// How often a waiting bench looks for builds again.
const POLL: Duration = Duration::from_secs(10);

/// `cpu · kernel · governor` of this machine.
pub(crate) fn describe() -> String {
    format!("{} · {} · {}", cpu(), kernel(), governor())
}

/// 16 hex chars of `describe`: part of the base cache key.
pub(crate) fn fingerprint() -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();

    describe().hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn cpu() -> String {
    let linux = std::fs::read_to_string("/proc/cpuinfo").ok().and_then(|text| {
        text.lines()
            .find(|line| line.starts_with("model name"))
            .and_then(|line| line.split_once(':'))
            .map(|(_, name)| name.trim().to_string())
    });

    let cores = std::thread::available_parallelism().map_or(0, std::num::NonZero::get);
    let name = linux
        .or_else(|| output("sysctl", &["-n", "machdep.cpu.brand_string"]))
        .unwrap_or_else(|| std::env::consts::ARCH.to_string());

    format!("{name} ×{cores}")
}

fn kernel() -> String {
    output("uname", &["-sr"]).unwrap_or_else(|| std::env::consts::OS.to_string())
}

fn governor() -> String {
    std::fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor")
        .map_or_else(|_| "–".into(), |text| text.trim().to_string())
}

fn output(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;

    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();

    (output.status.success() && !text.is_empty()).then_some(text)
}

/// The machine-wide lock: 1 measurement at a time, every repo, every thread.
pub(crate) fn lock_path() -> PathBuf {
    crate::engine::data_dir().join("bench").join("machine.lock")
}

/// Names of build processes in NAMES (1 process name per line, `ps -A -o comm=`).
pub(crate) fn builders(names: &str) -> Vec<String> {
    let mut found: Vec<String> = names
        .lines()
        .map(|line| line.trim().rsplit('/').next().unwrap_or_default().to_string())
        .filter(|name| BUILDERS.contains(&name.as_str()))
        .collect();

    found.sort();
    found.dedup();

    found
}

/// The build processes that run now (0 `ps`: none known).
pub(crate) fn building() -> Vec<String> {
    output("ps", &["-A", "-o", "comm="]).map_or_default(|names| builders(&names))
}

/// Wait until 0 build runs, at most PATIENCE. Err: still builds then (their names).
pub(crate) fn wait_quiet(patience: Duration) -> Result<(), String> {
    // tests: other test binaries and agents compile on this machine at any time
    if cfg!(test) {
        return Ok(());
    }

    let started = Instant::now();

    loop {
        let found = building();

        if found.is_empty() {
            return Ok(());
        }

        if started.elapsed() > patience {
            return Err(found.join(", "));
        }

        std::thread::sleep(POLL);
    }
}

#[cfg(test)]
#[path = "bench_machine_tests.rs"]
mod tests;
