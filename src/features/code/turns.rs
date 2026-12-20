//! What an agent does in its turn, and to which files: how long each is locked for it.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::marks::Text;

/// An agent's "done" counts after this: its last write lands 1st.
const SETTLE: Duration = Duration::from_millis(400);
/// An agent that runs something (tests, a build) holds its files this long.
const RUN: Duration = Duration::from_secs(3);
/// 0 edit of the agent for this long: its files open.
const QUIET: Duration = Duration::from_secs(30);
/// The most a file is locked per turn, all its locks together: after it only the owner's yes locks it.
pub(super) const MOST: Duration = Duration::from_mins(2);
/// An ask that the agent's host no longer repeats is over.
const ASKING: Duration = Duration::from_secs(3);

/// An agent of a thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Who {
    pub thread: String,
    pub agent: String,
}

/// Why a file stays the owner's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Why {
    Unsaved,
    /// The cursor is in it.
    Here,
    /// A list or a half typed command is open: the editor can't say.
    Busy,
    /// Locked for `MOST` already.
    Spent,
}

impl Why {
    /// What the agent reads.
    pub(super) fn told(self) -> &'static str {
        match self {
            Self::Unsaved => "unsaved edits",
            Self::Here => "the cursor is in it",
            Self::Busy => "their editor waits for a key",
            Self::Spent => "you held it for 2 minutes",
        }
    }
}

/// What the owner's editor says about 1 file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Owner {
    /// None: 0 answer.
    pub unsaved: Option<bool>,
    /// The cursor is in it, and the owner worked in this editor.
    pub here: bool,
}

#[derive(Debug)]
pub(super) struct Ask {
    pub why: Why,
    pub since: Instant,
    pub(super) seen: Instant,
    /// When the editor was last asked: 0 key since = the same answer.
    pub(super) looked: Instant,
}

/// The lines an edit left, in the file as it is now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Change {
    pub at: Instant,
    pub first: u32,
    pub last: u32,
    /// The owner did not press a key since the file is theirs again.
    pub fresh: bool,
}

#[derive(Debug)]
pub(super) struct Held {
    pub file: PathBuf,
    /// It is the agent's since then.
    pub(super) since: Option<Instant>,
    pub(super) used: Duration,
    pub(super) done: Option<Instant>,
    /// The owner said yes to its next lock.
    pub(super) granted: bool,
    /// The owner closed the question: once per file and turn.
    pub(super) closed: bool,
    /// The agent gave up on it.
    pub(super) missed: bool,
    pub ask: Option<Ask>,
    pub change: Option<Change>,
    /// Its lines on the disk, to find them on a screen.
    pub text: Option<Text>,
    /// Its text before the agent's next edit.
    pub(super) before: String,
    pub added: usize,
    pub removed: usize,
}

impl Held {
    pub(super) fn new(file: &Path) -> Self {
        Self {
            file: file.to_path_buf(),
            since: None,
            used: Duration::ZERO,
            done: None,
            granted: false,
            closed: false,
            missed: false,
            ask: None,
            change: None,
            text: None,
            before: String::new(),
            added: 0,
            removed: 0,
        }
    }

    pub(super) fn used(&self, now: Instant) -> Duration {
        self.used + self.since.map_or(Duration::ZERO, |since| now - since)
    }

    /// True: it was locked.
    pub(super) fn open(&mut self, now: Instant) -> bool {
        self.used = self.used(now);
        self.done = None;
        self.since.take().is_some()
    }

    pub(super) fn locked(&self) -> bool {
        self.since.is_some()
    }
}

#[derive(Debug)]
pub(super) struct Turn {
    pub who: Who,
    /// The checkout it works in.
    pub dir: PathBuf,
    /// When it started, as files on the disk are dated.
    pub wall: std::time::SystemTime,
    pub ended: Option<Instant>,
    /// The owner stopped it.
    pub stopped: bool,
    pub(super) running: Option<(Instant, String)>,
    /// Its last lock or edit.
    pub(super) active: Instant,
    pub(super) heard: Instant,
    pub files: Vec<Held>,
}

impl Turn {
    pub(super) fn new(who: Who, dir: &Path, now: Instant) -> Self {
        Self {
            who,
            dir: dir.to_path_buf(),
            wall: std::time::SystemTime::now(),
            ended: None,
            stopped: false,
            running: None,
            active: now,
            heard: now,
            files: Vec::new(),
        }
    }

    pub(super) fn held(&mut self, file: &Path) -> &mut Held {
        let at = self.files.iter().position(|held| held.file == file).unwrap_or_else(|| {
            self.files.push(Held::new(file));
            self.files.len() - 1
        });

        &mut self.files[at]
    }

    /// It works in the checkout ROOT, or on a file there.
    pub(super) fn concerns(&self, root: &Path) -> bool {
        self.dir == root || self.files.iter().any(|held| held.file.starts_with(root))
    }

    /// The file it ended without.
    pub(super) fn missed(&self) -> Option<&Path> {
        self.files
            .iter()
            .find(|held| held.missed && self.ended.is_some())
            .map(|held| held.file.as_path())
    }

    /// What it runs that takes long enough to open its files: a file it got meanwhile counts anew.
    pub(super) fn runs(&self, now: Instant) -> Option<&str> {
        self.running
            .as_ref()
            .filter(|(since, _)| now - (*since).max(self.active) >= RUN)
            .map(|(_, what)| what.as_str())
    }

    pub(super) fn open_all(&mut self, now: Instant) -> bool {
        self.files
            .iter_mut()
            .filter_map(|held| held.open(now).then_some(()))
            .count()
            > 0
    }

    /// The limits at NOW; true: a file opened, a question went.
    pub(super) fn tick(&mut self, now: Instant) -> bool {
        let over = self.runs(now).is_some() || now - self.active >= QUIET;
        let mut changed = over && self.open_all(now);

        for held in &mut self.files {
            let done = held.done.is_some_and(|done| now >= done + SETTLE);

            changed |= (done || held.used(now) >= MOST) && held.open(now);

            let gone = held.ask.take_if(|ask| now - ask.seen >= ASKING).is_some();

            held.missed |= gone;
            changed |= gone;
        }

        changed
    }

    /// (files changed, lines added, lines removed).
    pub(super) fn sum(&self) -> (usize, usize, usize) {
        self.files
            .iter()
            .filter(|held| held.change.is_some())
            .fold((0, 0, 0), |(files, added, removed), held| {
                (files + 1, added + held.added, removed + held.removed)
            })
    }
}
