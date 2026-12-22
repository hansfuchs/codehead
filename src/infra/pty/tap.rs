//! Reads along with a PTY for the marks a shell puts around each command (OSC 133): how its last one ended.

use std::fs::File;
use std::io::{Read, Result};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};

use alacritty_terminal::event::{OnResize, WindowSize};
use alacritty_terminal::tty::{ChildEvent, EventedPty, EventedReadWrite, Pty};
use polling::{Event, PollMode, Poller};

/// Ctrl+c ended it: the owner did that, so it is 0 failure.
pub(crate) const INTERRUPTED: i32 = 130;

const MARK: &[u8] = b"\x1b]133;";
/// The longest rest of a mark worth keeping: fish adds the whole command line to its start mark.
const LONGEST: usize = 24;

/// How the shell's last command ended.
#[derive(Default)]
pub(crate) struct Exits {
    code: AtomicI32,
    /// The code belongs to the last command: none started since.
    known: AtomicBool,
    /// A command started and did not end yet: bash and zsh tell the last code again at each prompt.
    runs: AtomicBool,
    /// How many commands failed.
    failures: AtomicU64,
}

impl Exits {
    /// The last command's exit code; None: one runs, or the shell marks none.
    pub(crate) fn last(&self) -> Option<i32> {
        self.known
            .load(Ordering::Acquire)
            .then(|| self.code.load(Ordering::Relaxed))
    }

    pub(crate) fn failures(&self) -> u64 {
        self.failures.load(Ordering::Relaxed)
    }

    fn started(&self) {
        self.known.store(false, Ordering::Release);
        self.runs.store(true, Ordering::Relaxed);
    }

    fn ended(&self, code: i32) {
        if !self.runs.swap(false, Ordering::Relaxed) {
            return;
        }

        self.code.store(code, Ordering::Relaxed);
        self.known.store(true, Ordering::Release);

        if code != 0 && code != INTERRUPTED {
            self.failures.fetch_add(1, Ordering::Relaxed);

            // a hidden terminal wakes 0 frame with its output: a failure does
            crate::infra::bus::changed();
        }
    }
}

/// Finds the marks in what the shell writes, also one that 2 reads cut in half.
#[derive(Default)]
struct Scanner {
    /// How many bytes of `MARK` matched.
    matched: usize,
    /// The mark's rest, once all of `MARK` did.
    rest: Vec<u8>,
}

impl Scanner {
    fn scan(&mut self, bytes: &[u8], exits: &Exits) {
        for &byte in bytes {
            self.take(byte, exits);
        }
    }

    fn take(&mut self, byte: u8, exits: &Exits) {
        if self.matched < MARK.len() {
            self.matched = match byte {
                _ if byte == MARK[self.matched] => self.matched + 1,
                0x1b => 1,
                _ => 0,
            };
        } else if byte == 0x07 || byte == 0x1b {
            self.end(exits);
            self.matched = usize::from(byte == 0x1b);
        } else if self.rest.len() < LONGEST {
            self.rest.push(byte);
        }
    }

    fn end(&mut self, exits: &Exits) {
        let rest = String::from_utf8_lossy(&std::mem::take(&mut self.rest)).into_owned();
        let mut parts = rest.split(';');

        match parts.next() {
            Some("C") => exits.started(),
            Some("D") => exits.ended(parts.next().and_then(|code| code.parse().ok()).unwrap_or(0)),
            _ => {}
        }
    }
}

/// The PTY's read end, read along.
pub(super) struct Tap {
    file: File,
    scanner: Scanner,
    exits: Arc<Exits>,
}

impl Read for Tap {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        let count = self.file.read(buf)?;

        self.scanner.scan(&buf[..count], &self.exits);

        Ok(count)
    }
}

/// alacritty's PTY with a tap on its reader.
pub(super) struct Tapped {
    pty: Pty,
    tap: Tap,
}

impl Tapped {
    pub(super) fn new(pty: Pty, exits: Arc<Exits>) -> Result<Self> {
        let tap = Tap {
            file: pty.file().try_clone()?,
            scanner: Scanner::default(),
            exits,
        };

        Ok(Self { pty, tap })
    }
}

impl EventedReadWrite for Tapped {
    type Reader = Tap;
    type Writer = File;

    unsafe fn register(&mut self, poll: &Arc<Poller>, interest: Event, mode: PollMode) -> Result<()> {
        // SAFETY: the caller's promise, passed on: the PTY lives as long as its registration
        unsafe { self.pty.register(poll, interest, mode) }
    }

    fn reregister(&mut self, poll: &Arc<Poller>, interest: Event, mode: PollMode) -> Result<()> {
        self.pty.reregister(poll, interest, mode)
    }

    fn deregister(&mut self, poll: &Arc<Poller>) -> Result<()> {
        self.pty.deregister(poll)
    }

    fn reader(&mut self) -> &mut Tap {
        &mut self.tap
    }

    fn writer(&mut self) -> &mut File {
        self.pty.writer()
    }
}

impl EventedPty for Tapped {
    fn next_child_event(&mut self) -> Option<ChildEvent> {
        self.pty.next_child_event()
    }
}

impl OnResize for Tapped {
    fn on_resize(&mut self, size: WindowSize) {
        self.pty.on_resize(size);
    }
}

#[cfg(test)]
#[path = "pty_tap_tests.rs"]
mod tests;
