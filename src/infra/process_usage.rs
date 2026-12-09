//! What each thread's processes use (`process::per_thread`): CPU, RAM, listening TCP ports.
//! Linux reads `/proc` (paradev's port scanner does the same: 0 `lsof` child per scan).
// shortcut: Linux only (macOS: the counts only), add `proc_pidinfo` when a Mac user asks.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;

/// The processes of 1 thread.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Usage {
    pub processes: usize,
    pub rss_kib: u64,
    /// CPU since the last read, in % of 1 core. None: the 1st read.
    #[serde(default)]
    pub cpu: Option<u32>,
    /// TCP ports they listen on, sorted.
    #[serde(default)]
    pub ports: Vec<u16>,
}

/// CPU ticks per thread at the last read: the next read's CPU % is the difference.
static LAST: Mutex<Option<(Instant, HashMap<String, u64>)>> = Mutex::new(None);

/// Thread id → what its processes PIDS ((pid, thread id)) use.
pub(crate) fn of(pids: &[(u32, String)]) -> HashMap<String, Usage> {
    let listeners = listeners();
    let page_kib = sysconf(libc::_SC_PAGESIZE) / 1024;
    let mut usage: HashMap<String, Usage> = HashMap::new();
    let mut ticks: HashMap<String, u64> = HashMap::new();

    for (pid, thread) in pids {
        let entry = usage.entry(thread.clone()).or_default();

        entry.processes += 1;
        entry.ports.extend(ports_of(*pid, &listeners));

        if let Some((used, rss_pages)) = std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()
            .and_then(|text| parse_stat(&text))
        {
            *ticks.entry(thread.clone()).or_default() += used;
            entry.rss_kib += rss_pages * page_kib;
        }
    }

    add_cpu(&mut usage, ticks);

    for entry in usage.values_mut() {
        entry.ports.sort_unstable();
        entry.ports.dedup();
    }

    usage
}

/// CPU % of each thread in USAGE: TICKS against the last read's.
fn add_cpu(usage: &mut HashMap<String, Usage>, ticks: HashMap<String, u64>) {
    let Ok(mut last) = LAST.lock() else {
        return;
    };

    let now = Instant::now();
    let hertz = sysconf(libc::_SC_CLK_TCK);

    if let Some((at, before)) = last.as_ref() {
        let seconds = now.duration_since(*at).as_secs_f64();

        for (thread, entry) in usage.iter_mut() {
            let now_ticks = ticks.get(thread).copied().unwrap_or(0);

            entry.cpu = before
                .get(thread)
                .map(|then| cpu_percent(*then, now_ticks, seconds, hertz));
        }
    }

    *last = Some((now, ticks));
}

/// % of 1 core from THEN to NOW ticks in SECONDS at HERTZ ticks/s; an ended process: 0.
fn cpu_percent(then: u64, now: u64, seconds: f64, hertz: u64) -> u32 {
    if seconds <= 0.0 || hertz == 0 {
        return 0;
    }

    let used = now.saturating_sub(then) as f64 / hertz as f64;

    (used / seconds * 100.0).round() as u32
}

/// `/proc/<pid>/stat`: (utime + stime ticks, rss pages). The name in `()` can hold spaces.
fn parse_stat(text: &str) -> Option<(u64, u64)> {
    let fields: Vec<&str> = text.get(text.rfind(')')? + 1..)?.split_whitespace().collect();
    let field = |number: usize| fields.get(number - 3)?.parse::<u64>().ok();

    Some((field(14)? + field(15)?, field(24)?))
}

/// Socket inode → port of every listening TCP socket (`/proc/net/tcp`, `tcp6`).
// shortcut: the reader's network namespace only, an agent in a netns of its own shows 0 port
fn listeners() -> HashMap<u64, u16> {
    ["/proc/net/tcp", "/proc/net/tcp6"]
        .iter()
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .flat_map(|text| text.lines().filter_map(parse_listener).collect::<Vec<_>>())
        .collect()
}

/// 1 row of `/proc/net/tcp`: (inode, port) when it listens (state `0A`).
fn parse_listener(line: &str) -> Option<(u64, u16)> {
    let columns: Vec<&str> = line.split_whitespace().collect();
    if columns.get(3) != Some(&"0A") {
        return None;
    }

    let port = u16::from_str_radix(columns.get(1)?.rsplit(':').next()?, 16).ok()?;
    let inode = columns.get(9)?.parse::<u64>().ok()?;

    Some((inode, port))
}

/// The ports PID listens on: its fds that are sockets in LISTENERS.
fn ports_of(pid: u32, listeners: &HashMap<u64, u16>) -> Vec<u16> {
    let Ok(fds) = std::fs::read_dir(format!("/proc/{pid}/fd")) else {
        return Vec::new();
    };

    fds.flatten()
        .filter_map(|fd| std::fs::read_link(fd.path()).ok())
        .filter_map(|target| {
            let inode = target.to_str()?.strip_prefix("socket:[")?.strip_suffix(']')?;

            listeners.get(&inode.parse::<u64>().ok()?).copied()
        })
        .collect()
}

fn sysconf(name: libc::c_int) -> u64 {
    // SAFETY: sysconf(3) reads a constant of the system; 0 memory is touched
    u64::try_from(unsafe { libc::sysconf(name) }).unwrap_or(0)
}

#[cfg(test)]
#[path = "process_usage_tests.rs"]
mod tests;
