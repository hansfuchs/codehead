//! Reads 1 env variable of this user's processes; one macOS hides (Apple's own binaries) takes its parent's value.

use std::collections::HashMap;

/// The environment of 1 process, as far as NAME goes.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Seen {
    Value(String),
    Without,
    /// 0 bytes readable (macOS: a platform binary)
    Hidden,
}

/// (pid, value of NAME) of this user's processes with NAME, own or inherited, without this process. Sorted by pid.
pub(crate) fn values(name: &str) -> Vec<(u32, String)> {
    let me = std::process::id();
    let prefix = format!("{name}=");
    let mut reader = Reader::default();

    let seen: HashMap<u32, Seen> = pids()
        .into_iter()
        .filter(|pid| *pid != me && *pid != 0)
        .filter_map(|pid| Some((pid, seen_in(&reader.environ(pid)?, &prefix))))
        .collect();

    let mut found: Vec<(u32, String)> = seen
        .keys()
        .filter_map(|pid| Some((*pid, inherited(*pid, &seen, parent)?)))
        .collect();

    found.sort_unstable();

    found
}

fn seen_in(environ: &[u8], prefix: &str) -> Seen {
    if environ.is_empty() {
        return Seen::Hidden;
    }

    environ
        .split(|byte| *byte == 0)
        .find_map(|pair| pair.strip_prefix(prefix.as_bytes()))
        .map_or(Seen::Without, |value| {
            Seen::Value(String::from_utf8_lossy(value).into_owned())
        })
}

/// The value of PID; hidden: its nearest readable parent's. None: a parent the scan did not see.
fn inherited(pid: u32, seen: &HashMap<u32, Seen>, parent: impl Fn(u32) -> Option<u32>) -> Option<String> {
    let mut at = pid;

    // a bound: a pid reused while the scan runs can make a cycle
    for _ in 0..64 {
        match seen.get(&at)? {
            Seen::Value(value) => return Some(value.clone()),
            Seen::Without => return None,
            Seen::Hidden => at = parent(at)?,
        }
    }

    None
}

#[cfg(target_os = "macos")]
fn parent(pid: u32) -> Option<u32> {
    info(pid).map(|info| info.pbi_ppid)
}

/// When PID started, in ms since the epoch.
#[cfg(target_os = "macos")]
pub(crate) fn started(pid: u32) -> Option<u64> {
    info(pid).map(|info| info.pbi_start_tvsec * 1_000)
}

#[cfg(target_os = "macos")]
fn info(pid: u32) -> Option<libc::proc_bsdinfo> {
    // SAFETY: proc_bsdinfo is plain data: all zero bytes is a valid value
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = i32::try_from(std::mem::size_of::<libc::proc_bsdinfo>()).ok()?;

    // SAFETY: INFO holds SIZE bytes; the kernel writes at most that many
    let got = unsafe {
        libc::proc_pidinfo(
            i32::try_from(pid).ok()?,
            libc::PROC_PIDTBSDINFO,
            0,
            (&raw mut info).cast(),
            size,
        )
    };

    (got == size).then_some(info)
}

#[cfg(target_os = "linux")]
fn parent(pid: u32) -> Option<u32> {
    stat(pid, 1)
}

/// When PID started, in ms since the epoch.
#[cfg(target_os = "linux")]
pub(crate) fn started(pid: u32) -> Option<u64> {
    let machine = std::fs::read_to_string("/proc/stat").ok()?;
    let booted: u64 = machine
        .lines()
        .find_map(|line| line.strip_prefix("btime "))?
        .trim()
        .parse()
        .ok()?;

    // SAFETY: sysconf only reads a constant of the system.
    let ticks = u64::try_from(unsafe { libc::sysconf(libc::_SC_CLK_TCK) }).ok()?;

    Some(booted * 1_000 + stat::<u64>(pid, 19)? * 1_000 / ticks.max(1))
}

/// Field NTH of `/proc/<pid>/stat` after the command in parentheses: state, ppid, …, 19: the start.
#[cfg(target_os = "linux")]
fn stat<T: std::str::FromStr>(pid: u32, nth: usize) -> Option<T> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;

    stat.rsplit_once(')')?.1.split_whitespace().nth(nth)?.parse().ok()
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub(crate) fn started(_pid: u32) -> Option<u64> {
    None
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn parent(_pid: u32) -> Option<u32> {
    None
}

/// PID still runs (or is a zombie its parent did not reap yet), another user's too. 0: never.
pub(crate) fn alive(pid: u32) -> bool {
    let Ok(pid) = i32::try_from(pid) else {
        return false;
    };

    // SAFETY: kill(2) with signal 0 sends nothing, only checks the pid; 0 memory is touched.
    let reached = unsafe { libc::kill(pid, 0) == 0 };

    pid != 0 && (reached || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM))
}

#[cfg(target_os = "linux")]
fn pids() -> Vec<u32> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };

    entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
        .collect()
}

#[cfg(target_os = "macos")]
fn pids() -> Vec<u32> {
    // SAFETY: a null buffer: proc_listallpids returns the count only
    let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
    let Ok(count) = usize::try_from(count) else {
        return Vec::new();
    };

    // room for processes started between the 2 calls
    let mut pids: Vec<libc::pid_t> = vec![0; count + 64];
    let size = i32::try_from(std::mem::size_of_val(pids.as_slice())).unwrap_or(i32::MAX);

    // SAFETY: the buffer holds SIZE bytes; the kernel writes at most that many
    let got = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), size) };

    pids.truncate(usize::try_from(got).unwrap_or(0).min(pids.len()));

    pids.into_iter().filter_map(|pid| u32::try_from(pid).ok()).collect()
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn pids() -> Vec<u32> {
    Vec::new()
}

/// Reads environments; macOS: 1 buffer for every process (`kern.argmax` bytes).
#[derive(Default)]
struct Reader {
    #[cfg(target_os = "macos")]
    buffer: Vec<u8>,
}

impl Reader {
    #[cfg(target_os = "linux")]
    fn environ(&mut self, pid: u32) -> Option<Vec<u8>> {
        let _ = self;

        std::fs::read(format!("/proc/{pid}/environ")).ok()
    }

    #[cfg(target_os = "macos")]
    fn environ(&mut self, pid: u32) -> Option<Vec<u8>> {
        if self.buffer.is_empty() {
            self.buffer = vec![0; argmax()];
        }

        let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, i32::try_from(pid).ok()?];
        let mut size = self.buffer.len();

        // SAFETY: MIB names 3 levels; the kernel writes at most SIZE bytes into the buffer and sets SIZE to the count
        let status = unsafe {
            libc::sysctl(
                mib.as_mut_ptr(),
                3,
                self.buffer.as_mut_ptr().cast(),
                &raw mut size,
                std::ptr::null_mut(),
                0,
            )
        };

        (status == 0).then(|| environ_of_procargs(&self.buffer[..size.min(self.buffer.len())]))?
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    fn environ(&mut self, _pid: u32) -> Option<Vec<u8>> {
        None
    }
}

/// `kern.argmax`: the size of the largest argument area.
#[cfg(target_os = "macos")]
fn argmax() -> usize {
    let mut mib = [libc::CTL_KERN, libc::KERN_ARGMAX];
    let mut value: libc::c_int = 0;
    let mut size = std::mem::size_of::<libc::c_int>();

    // SAFETY: MIB names 2 levels; VALUE holds SIZE bytes
    let status = unsafe {
        libc::sysctl(
            mib.as_mut_ptr(),
            2,
            (&raw mut value).cast(),
            &raw mut size,
            std::ptr::null_mut(),
            0,
        )
    };

    usize::try_from(value).ok().filter(|_| status == 0).unwrap_or(1 << 20)
}

/// The environment in AREA: argc (4 bytes), exec path, padding, argc arguments, then `NAME=value` strings, 0 separated.
#[cfg_attr(not(target_os = "macos"), cfg(test))]
fn environ_of_procargs(area: &[u8]) -> Option<Vec<u8>> {
    let argc = usize::try_from(i32::from_ne_bytes(area.get(..4)?.try_into().ok()?)).ok()?;
    let rest = area.get(4..)?;
    let path_end = rest.iter().position(|byte| *byte == 0)?;
    let mut strings = rest[path_end..]
        .split(|byte| *byte == 0)
        .skip_while(|string| string.is_empty())
        .skip(argc);

    let environ: Vec<&[u8]> = strings.by_ref().take_while(|string| !string.is_empty()).collect();

    Some(environ.join(&0))
}

#[cfg(test)]
#[path = "process_environ_tests.rs"]
mod tests;
