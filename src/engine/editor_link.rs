//! The line between a thread's host and the code tabs of every codehead window on this machine:
//! before an agent changes a file, the host asks each window, and each tells what the agent
//! does. 1 socket per window in the host's temp dir, which every sandbox hides.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// How the names of the windows' sockets start (`engine::sweep_host_temp` keeps them).
pub(super) const PREFIX: &str = "editor-";

/// How long a window may take for an answer: its editor holds the owner's keys meanwhile.
const ANSWER: Duration = Duration::from_secs(2);
/// A window that did not answer counts as silent this long: every look at it costs `ANSWER`.
const SILENT: Duration = Duration::from_secs(30);

/// What AGENT on THREAD does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Message {
    pub thread: String,
    pub agent: String,
    #[serde(flatten)]
    pub news: News,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "news", rename_all = "snake_case")]
pub(crate) enum News {
    /// Its turn started in checkout DIR.
    Started {
        dir: PathBuf,
    },
    /// It wants to change FILE: the 1 message whose answer counts.
    Claim {
        file: PathBuf,
    },
    Edited {
        file: PathBuf,
    },
    /// It runs something that is 0 edit.
    Running {
        what: String,
    },
    Ran,
    /// It will not change FILE again in this turn.
    Done {
        file: PathBuf,
    },
    /// It waits for the owner's answer.
    Asks,
    Ended,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "answer", rename_all = "snake_case")]
pub(crate) enum Answer {
    /// The file is in 0 editor of this window that codehead can lock.
    Free,
    /// The file is the agent's: the owner's keys do not reach it.
    Locked,
    /// The file is the owner's now.
    Wait { why: String },
}

impl Answer {
    fn silent() -> Self {
        Self::Wait {
            why: "a codehead window does not answer".into(),
        }
    }
}

fn sockets(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(PREFIX))
        .map(|entry| entry.path())
        .collect()
}

/// A codehead window is open on this machine (or one left its socket).
pub(crate) fn any_window() -> bool {
    super::ensure_host_temp_dir().is_ok_and(|dir| !sockets(&dir).is_empty())
}

/// What every window says to MESSAGE. 0 window: empty.
pub(crate) fn ask(message: &Message) -> Vec<Answer> {
    super::ensure_host_temp_dir().map_or_default(|dir| ask_in(&dir, message))
}

fn ask_in(dir: &Path, message: &Message) -> Vec<Answer> {
    static QUIET: Mutex<Option<HashMap<PathBuf, Instant>>> = Mutex::new(None);

    let quiet = || QUIET.lock().unwrap_or_else(PoisonError::into_inner);

    let ask = |socket: PathBuf| {
        let silent = |at: &Instant| at.elapsed() < SILENT;
        if quiet().get_or_insert_default().get(&socket).is_some_and(silent) {
            return Some(Answer::silent());
        }

        let Ok(stream) = UnixStream::connect(&socket) else {
            // its window is gone
            let _ = std::fs::remove_file(&socket);

            return None;
        };

        let answer = exchange(&stream, message);

        if answer.is_none() {
            quiet().get_or_insert_default().insert(socket, Instant::now());
        }

        Some(answer.unwrap_or_else(Answer::silent))
    };

    sockets(dir).into_iter().filter_map(ask).collect()
}

fn exchange(mut stream: &UnixStream, message: &Message) -> Option<Answer> {
    let line = serde_json::to_string(message).ok()?;
    let mut reply = String::new();

    stream.set_read_timeout(Some(ANSWER)).ok()?;
    writeln!(stream, "{line}").ok()?;
    BufReader::new(stream).read_line(&mut reply).ok()?;

    serde_json::from_str(&reply).ok()
}

fn ask_each(messages: Receiver<Message>) {
    for message in messages {
        ask(&message);
    }
}

/// MESSAGE to every window, in order, off the caller's thread.
pub(crate) fn tell(message: Message) {
    static TELLER: OnceLock<Sender<Message>> = OnceLock::new();

    let teller = TELLER.get_or_init(|| {
        let (sender, messages) = channel::<Message>();

        std::thread::spawn(move || ask_each(messages));
        sender
    });

    let _ = teller.send(message);
}

/// This window answers the hosts with HANDLER from now on (once per process).
pub(crate) fn listen(handler: fn(Message) -> Answer) {
    static LISTENING: OnceLock<()> = OnceLock::new();

    LISTENING.get_or_init(|| {
        let name = format!("{PREFIX}{}.sock", std::process::id());

        if let Ok(socket) = super::host_temp(&name) {
            serve(&socket, handler);
        }
    });
}

fn serve(socket: &Path, handler: fn(Message) -> Answer) {
    let _ = std::fs::remove_file(socket);

    let Ok(listener) = UnixListener::bind(socket) else {
        return;
    };

    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || reply(&stream, handler));
        }
    });
}

fn reply(mut stream: &UnixStream, handler: fn(Message) -> Answer) {
    let mut line = String::new();
    if BufReader::new(stream).read_line(&mut line).is_err() {
        return;
    }

    // a host of another build: the rules for unsaved text still hold in the editor
    let answer = serde_json::from_str(&line).map_or(Answer::Free, handler);

    if let Ok(answer) = serde_json::to_string(&answer) {
        let _ = writeln!(stream, "{answer}");
    }
}

#[cfg(test)]
#[path = "editor_link_tests.rs"]
mod tests;
