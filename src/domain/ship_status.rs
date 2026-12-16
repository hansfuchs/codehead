//! What "commit thread" / "commit all" (changes view) does now, per thread, in this process: the chat's ship row, the commit box and
//! the thread cards read it. A ship runs off the UI thread and outlives the thread view: its end
//! (the drafted message, the error) stays here until the next ship or a dismiss.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;

/// Max. lines of the check's output kept (the details box shows them).
const TAIL_MAX: usize = 200;

/// The step a ship is at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Check,
    Stage,
    Draft,
}

impl Step {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Stage => "stage",
            Self::Draft => "message draft",
        }
    }
}

/// How a ship ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum End {
    /// Checks passed, all staged, the message drafted.
    Drafted(String),
    /// Checks passed, every change went to N commits for other threads on the checkout.
    Committed(usize),
    /// The check failed: its failures went to the agent.
    CheckFailed,
    /// A step broke (git, the side model): the error.
    Broke(String),
}

#[derive(Clone, Debug)]
pub(crate) struct Status {
    pub started: Instant,
    /// What the check runs (`just check`) or "0 check".
    pub check: String,
    pub step: Step,
    /// The check's output so far, its last `TAIL_MAX` lines.
    pub output: Vec<String>,
    pub ended: Option<(Instant, End)>,
}

impl Status {
    pub(crate) fn running(&self) -> bool {
        self.ended.is_none()
    }

    /// Seconds from the start to the end (or to now).
    pub(crate) fn seconds(&self) -> u64 {
        self.ended
            .as_ref()
            .map_or_else(|| self.started.elapsed(), |(at, _)| at.duration_since(self.started))
            .as_secs()
    }

    /// 1 line: what runs now, or how the ship ended.
    pub(crate) fn summary(&self) -> String {
        let seconds = self.seconds();

        match &self.ended {
            None if self.step == Step::Check => format!("commit: {} runs · {seconds}s", self.check),
            None => format!("commit: {} · {seconds}s", self.step.label()),
            Some((_, End::Drafted(_))) => format!("commit: ready to commit · {seconds}s"),
            Some((_, End::Committed(others))) => {
                format!(
                    "commit: {} for other threads · 0 changes of this thread · {seconds}s",
                    crate::domain::naming::counted(*others, "commit")
                )
            }
            Some((_, End::CheckFailed)) => format!("commit: {} failed · failures sent to the agent", self.check),
            Some((_, End::Broke(error))) => format!("commit: {} failed: {error}", self.step.label()),
        }
    }
}

static SHIPS: Mutex<Option<HashMap<String, Status>>> = Mutex::new(None);

fn with<T>(apply: impl FnOnce(&mut HashMap<String, Status>) -> T) -> T {
    let mut guard = SHIPS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);

    apply(guard.get_or_insert_with(HashMap::new))
}

fn update(thread: &str, apply: impl FnOnce(&mut Status)) {
    with(|ships| ships.get_mut(thread).map(apply));
    crate::infra::bus::changed();
}

/// A ship of THREAD starts (an ended one before it: gone).
pub(crate) fn begin(thread: &str, check: &str) {
    let status = Status {
        started: Instant::now(),
        check: check.to_string(),
        step: Step::Check,
        output: Vec::new(),
        ended: None,
    };

    with(|ships| ships.insert(thread.to_string(), status));
    crate::infra::bus::changed();
}

pub(crate) fn step(thread: &str, step: Step) {
    update(thread, |status| status.step = step);
}

/// 1 line of the check's output.
pub(crate) fn output(thread: &str, line: &str) {
    update(thread, |status| {
        status.output.push(line.to_string());

        let over = status.output.len().saturating_sub(TAIL_MAX);

        status.output.drain(..over);
    });
}

pub(crate) fn end(thread: &str, end: End) {
    update(thread, |status| status.ended = Some((Instant::now(), end)));
}

/// THREAD's ship: running or ended, until `clear`.
pub(crate) fn get(thread: &str) -> Option<Status> {
    with(|ships| ships.get(thread).cloned())
}

/// THREAD's ship runs now.
pub(crate) fn running(thread: &str) -> bool {
    with(|ships| ships.get(thread).is_some_and(Status::running))
}

/// The drafted message of THREAD's ended ship, once: the commit box takes it.
pub(crate) fn take_message(thread: &str) -> Option<String> {
    with(|ships| {
        let status = ships.get_mut(thread)?;
        let Some((at, End::Drafted(message))) = &status.ended else {
            return None;
        };

        let message = message.clone();

        status.ended = Some((*at, End::Drafted(String::new())));
        (!message.is_empty()).then_some(message)
    })
}

/// THREAD's ship row goes (a dismiss, a commit). A running ship stays.
pub(crate) fn clear(thread: &str) {
    with(|ships| {
        if ships.get(thread).is_some_and(|status| !status.running()) {
            ships.remove(thread);
        }
    });

    crate::infra::bus::changed();
}

#[cfg(test)]
#[path = "ship_status_tests.rs"]
mod tests;
