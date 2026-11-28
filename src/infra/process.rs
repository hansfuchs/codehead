//! A child process with a deadline: its own process group (a kill reaches its children), its
//! input on stdin (0 secret or long text on a command line: `ps` shows argv to every user,
//! Linux caps 1 argument at 128 KiB), killed with its group after the deadline.

use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::Duration;

/// What a finished child left.
#[derive(Debug, Default)]
pub(crate) struct Finished {
    /// None: killed (the deadline, a signal).
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub timed_out: bool,
}

impl Finished {
    pub(crate) fn success(&self) -> bool {
        self.code == Some(0)
    }

    /// Its stdout when it passed, else why NAME failed: 0 end within WAIT, or its last error line
    /// (stderr, else stdout: a hook prints there).
    pub(crate) fn text(&self, name: &str, wait: Duration) -> Result<String, String> {
        if self.success() {
            return Ok(String::from_utf8_lossy(&self.stdout).into_owned());
        }

        if self.timed_out {
            return Err(format!("{name}: 0 answer in {} s", wait.as_secs()));
        }

        let last = |bytes: &[u8]| {
            String::from_utf8_lossy(bytes)
                .lines()
                .map(str::trim)
                .rfind(|line| !line.is_empty())
                .map(str::to_string)
        };

        Err(last(&self.stderr)
            .or_else(|| last(&self.stdout))
            .unwrap_or_else(|| format!("{name} failed")))
    }
}

/// COMMAND with INPUT on its stdin (None: 0 stdin), at most WAIT. Err: it did not start.
pub(crate) fn run(mut command: Command, input: Option<&[u8]>, wait: Duration) -> Result<Finished, String> {
    let mut child = command
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .detached()
        .spawn()
        .map_err(|error| error.to_string())?;

    // a writer of its own: a child that writes a lot before it reads never blocks us
    let feeder = input
        .map(<[u8]>::to_vec)
        .zip(child.stdin.take())
        .map(|(bytes, mut stdin)| {
            std::thread::spawn(move || {
                let _ = stdin.write_all(&bytes);
            })
        });

    let stdout = child.stdout.take().map(drain);
    let stderr = child.stderr.take().map(drain);
    let status = wait_until(child, wait);

    if let Some(feeder) = feeder {
        let _ = feeder.join();
    }

    let joined = |reader: Option<std::thread::JoinHandle<Vec<u8>>>| reader.and_then(|reader| reader.join().ok());

    Ok(Finished {
        code: status.and_then(|status| status.code()),
        stdout: joined(stdout).unwrap_or_default(),
        stderr: joined(stderr).unwrap_or_default(),
        timed_out: status.is_none(),
    })
}

/// COMMAND with stdout and stderr in 1 pipe (the order it wrote), READ on a thread of its own
/// (it reads to the end: a reader that stops early leaves the command with SIGPIPE), at most
/// WAIT: (exit code, None when killed; timed out; what READ returned). Err: it did not start.
pub(crate) fn run_lines<T: Send + 'static>(
    mut command: Command,
    wait: Duration,
    read: impl FnOnce(std::io::PipeReader) -> T + Send + 'static,
) -> Result<(Option<i32>, bool, T), String> {
    let (reader, writer) = std::io::pipe().map_err(|error| error.to_string())?;
    let stderr = writer.try_clone().map_err(|error| error.to_string())?;
    let child = command
        .stdin(Stdio::null())
        .stdout(writer)
        .stderr(stderr)
        .detached()
        .spawn()
        .map_err(|error| error.to_string())?;

    // the pipe's write ends live in the child only: EOF once it and its children end
    drop(command);

    let lines = std::thread::spawn(move || read(reader));
    let status = wait_until(child, wait);
    let read = lines.join().map_err(|_| "the output reader failed".to_string())?;

    Ok((status.and_then(|status| status.code()), status.is_none(), read))
}

/// CHILD's end, at most WAIT (None: late). Then its group goes either way: what it left in the
/// background (a dev server, `sleep &`) holds its pipes open.
fn wait_until(mut child: std::process::Child, wait: Duration) -> Option<std::process::ExitStatus> {
    let pid = child.id();
    let (sender, receiver) = std::sync::mpsc::channel();

    // a waiter thread: the end is seen at once, 0 polling
    std::thread::spawn(move || {
        let _ = sender.send(child.wait());
    });

    let status = receiver.recv_timeout(wait).ok().and_then(Result::ok);

    kill_group(pid);

    status
}

/// READER's lines (bytes, lossy: a non-UTF-8 line never ends it) to LINE, to its end.
pub(crate) fn each_line(reader: impl Read, mut line: impl FnMut(&str)) {
    use std::io::BufRead;

    let mut buffered = std::io::BufReader::new(reader);
    let mut bytes = Vec::new();

    while buffered.read_until(b'\n', &mut bytes).is_ok_and(|read| read > 0) {
        line(&String::from_utf8_lossy(&bytes));
        bytes.clear();
    }
}

/// READER's lines to LINE, and the last KEEP bytes or so of them (up to twice as many while it
/// reads): a test run's summary and failures sit at its end.
pub(crate) fn tail_lines(reader: impl Read, keep: usize, mut line: impl FnMut(&str)) -> String {
    let mut tail = String::new();

    each_line(reader, |text| {
        line(text);
        tail.push_str(text);

        if tail.len() > 2 * keep {
            tail.drain(..tail.ceil_char_boundary(tail.len() - keep));
        }
    });

    tail
}

/// A child of its own session, without the terminal: an ssh passphrase or a gpg pin prompt
/// fails at once instead of stopping the child (a background group that reads the terminal)
/// until its deadline. A session leader leads its own group too (group id = its pid):
/// `kill_group` reaches its children. 0 `process_group(0)` before it: a group leader may not
/// start a session.
pub(crate) trait Detached {
    fn detached(&mut self) -> &mut Self;
}

impl Detached for Command {
    fn detached(&mut self) -> &mut Self {
        // SAFETY: setsid(2) is async-signal-safe; 0 memory is touched between fork and exec
        unsafe {
            self.pre_exec(|| {
                libc::setsid();
                Ok(())
            })
        }
    }
}

/// CHILD and its group ended gently: SIGTERM, up to GRACE to exit, then SIGKILL (what it left
/// behind goes too), reaped.
pub(crate) fn end_group(child: &mut std::process::Child, grace: Duration) {
    let Ok(group) = i32::try_from(child.id()) else {
        return;
    };

    let started = std::time::Instant::now();

    // SAFETY: kill(2) on the process group this process made; 0 memory is touched.
    unsafe { libc::kill(-group, libc::SIGTERM) };

    while started.elapsed() < grace && matches!(child.try_wait(), Ok(None)) {
        std::thread::sleep(Duration::from_millis(20));
    }

    kill_group(child.id());
    let _ = child.wait();
}

/// SIGKILL to the process group of PID (its own group: `process_group(0)` or a session).
pub(crate) fn kill_group(pid: u32) {
    let Ok(group) = i32::try_from(pid) else {
        return;
    };

    // SAFETY: kill(2) on a process group this process made; 0 memory is touched.
    unsafe { libc::kill(-group, libc::SIGKILL) };
}

/// Processes of this user whose environment names thread ID (`CODEHEAD_THREAD`): what its
/// agents and setup started, also the ones that left the harness's group (`setsid`, `nohup`).
/// Linux: from `/proc`; elsewhere: 0.
pub(crate) fn of_thread(id: &str) -> Vec<u32> {
    user_pids()
        .into_iter()
        .filter(|pid| thread_in_environ(*pid).as_deref() == Some(id))
        .collect()
}

/// `of_thread` for every thread in 1 scan: thread ID → how many processes.
pub(crate) fn per_thread() -> std::collections::HashMap<String, usize> {
    let mut counts = std::collections::HashMap::new();

    for thread in user_pids().into_iter().filter_map(thread_in_environ) {
        *counts.entry(thread).or_insert(0) += 1;
    }

    counts
}

/// The pids in `/proc` (only this user's environ files read), this process left out.
fn user_pids() -> Vec<u32> {
    let me = std::process::id();

    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };

    entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
        .filter(|pid| *pid != me)
        .collect()
}

/// The `CODEHEAD_THREAD` value in PID's environment (another user's process: None).
fn thread_in_environ(pid: u32) -> Option<String> {
    let environ = std::fs::read(format!("/proc/{pid}/environ")).ok()?;

    environ
        .split(|byte| *byte == 0)
        .find_map(|pair| pair.strip_prefix(b"CODEHEAD_THREAD="))
        .map(|value| String::from_utf8_lossy(value).into_owned())
}

/// PIDS ended: SIGTERM, up to GRACE, then SIGKILL to the ones still there. How many there were.
pub(crate) fn end_all(pids: &[u32], grace: Duration) -> usize {
    let signal = |pid: u32, number: i32| {
        if let Ok(pid) = i32::try_from(pid) {
            // SAFETY: kill(2) on 1 process of this user; 0 memory is touched.
            unsafe { libc::kill(pid, number) };
        }
    };

    let alive = |pid: &u32| std::path::Path::new(&format!("/proc/{pid}")).exists();

    for pid in pids {
        signal(*pid, libc::SIGTERM);
    }

    let started = std::time::Instant::now();

    while started.elapsed() < grace && pids.iter().any(alive) {
        std::thread::sleep(Duration::from_millis(50));
    }

    for pid in pids.iter().filter(|pid| alive(pid)) {
        signal(*pid, libc::SIGKILL);
    }

    pids.len()
}

fn drain(mut reader: impl Read + Send + 'static) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = reader.read_to_end(&mut bytes);

        bytes
    })
}

#[cfg(test)]
#[path = "process_tests.rs"]
mod tests;
