//! The stand-in: codehead under the name of a build or check program (`cargo`, `just`, …) on the
//! agents' PATH. It runs the real program with input, output, signals and exit code unchanged,
//! and notes how it ended for the chat's rows: program, arguments, folder, times, exit code.
//! Never the output.

use std::ffi::OsString;
use std::io::Write;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicI32, Ordering};

use serde::{Deserialize, Serialize};

/// shortcut: a fixed list, not the programs `.codehead/checks.toml` names; add those once a
/// project checks with another program.
pub(crate) const PROGRAMS: [&str; 7] = ["cargo", "just", "make", "npm", "pnpm", "pytest", "go"];
/// The file the notes go to: set by the host for each agent.
pub(crate) const NOTES_VAR: &str = "CODEHEAD_RAN";
/// The pid of the stand-in a program runs under: a `just check` holds its `cargo clippy`.
const PARENT_VAR: &str = "CODEHEAD_STAND_IN";

/// 1 run, 1 line of the notes.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Note {
    pub words: Vec<String>,
    pub dir: String,
    pub started: u64,
    pub ended: u64,
    /// None: a signal ended it.
    pub code: Option<i32>,
    pub pid: u32,
    pub parent: Option<u32>,
}

/// The program's pid, for the signal handler.
static CHILD: AtomicI32 = AtomicI32::new(0);

extern "C" fn forward(signal: libc::c_int) {
    let child = CHILD.load(Ordering::SeqCst);

    if child > 0 {
        // SAFETY: kill(2) is async-signal-safe
        unsafe { libc::kill(child, signal) };
    }
}

/// The binary runs as NAME: the real NAME, its end noted. Never returns.
pub(crate) fn main(name: &str) -> ! {
    use std::os::unix::process::CommandExt;

    let args: Vec<OsString> = std::env::args_os().skip(1).collect();

    let Some(real) = crate::infra::pushlock::real_bin(name) else {
        eprintln!("codehead: 0 {name} on PATH");
        std::process::exit(127);
    };

    let Some(notes) = std::env::var_os(NOTES_VAR) else {
        let error = Command::new(&real).args(&args).exec();

        eprintln!("codehead {name} stand-in: {error}");
        std::process::exit(126);
    };

    let started = now_ms();
    let spawned = Command::new(&real)
        .args(&args)
        .env(PARENT_VAR, std::process::id().to_string())
        .spawn();

    let mut child = match spawned {
        Ok(child) => child,
        Err(error) => {
            eprintln!("codehead {name} stand-in: {error}");
            std::process::exit(126);
        }
    };

    CHILD.store(child.id() as i32, Ordering::SeqCst);

    // after the spawn: an ignored signal stays ignored in the program
    // SAFETY: plain handlers, set before the stand-in starts a thread
    unsafe {
        // the terminal sends ^C and ^\ to the program as well (1 process group): the stand-in waits
        libc::signal(libc::SIGINT, libc::SIG_IGN);
        libc::signal(libc::SIGQUIT, libc::SIG_IGN);
        libc::signal(libc::SIGTERM, forward as *const () as libc::sighandler_t);
        libc::signal(libc::SIGHUP, forward as *const () as libc::sighandler_t);
    }

    let status = child.wait().ok();
    let words = std::iter::once(name.to_string()).chain(args.iter().map(|arg| arg.to_string_lossy().into_owned()));

    let note = Note {
        words: words.collect(),
        dir: std::env::current_dir().map_or_default(|dir| dir.display().to_string()),
        started,
        ended: now_ms(),
        code: status.and_then(|status| status.code()),
        pid: std::process::id(),
        parent: std::env::var(PARENT_VAR).ok().and_then(|pid| pid.parse().ok()),
    };

    // a note that cannot be written: the program still ran, its row has no verdict
    let _ = write_note(Path::new(&notes), &note);

    end_as(status)
}

/// The stand-in ends as the program did: its exit code, or the same signal.
fn end_as(status: Option<std::process::ExitStatus>) -> ! {
    let Some(status) = status else { std::process::exit(1) };

    if let Some(signal) = status.signal() {
        // SAFETY: the default action back, then the signal to the stand-in itself
        unsafe {
            libc::signal(signal, libc::SIG_DFL);
            libc::raise(signal);
        }

        std::process::exit(128 + signal);
    }

    std::process::exit(status.code().unwrap_or(1))
}

/// 1 line, 1 write: notes of programs that end at once never mix.
fn write_note(path: &Path, note: &Note) -> std::io::Result<()> {
    let mut line = serde_json::to_string(note).map_err(std::io::Error::other)?;

    line.push('\n');

    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(line.as_bytes())
}

/// The notes in PATH of runs that started at FROM or later.
/// shortcut: reads the whole file, which grows by 1 line per run for the life of the agent's
/// temp dir; cut it at turn start once calls end slowly in long-lived threads.
pub(crate) fn notes_since(path: &Path, from: u64) -> Vec<Note> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };

    text.lines()
        .filter_map(|line| serde_json::from_str::<Note>(line).ok())
        .filter(|note| note.started >= from)
        .collect()
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

#[cfg(test)]
#[path = "stand_in_tests.rs"]
mod tests;
