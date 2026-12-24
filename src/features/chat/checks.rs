//! The checks of the thread that were red once: still red, or fixed since.

use super::run::Call;
use super::{Item, Thread};
use crate::domain::outcome::causes::{causes, test_counts};
use crate::domain::outcome::command::Program;
use crate::domain::outcome::ended::Ended;

/// A check that failed in the thread: its last result (failed, or fixed by a later pass).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Check {
    pub command: String,
    /// `2 of 12 tests failed`, `exit 1`, `12 tests passed`.
    pub detail: String,
    pub failed: bool,
    /// The run of its last result (a click on the check opens it).
    pub key: usize,
    /// The item of that run (a click on the check scrolls to it).
    pub item: usize,
}

/// Records the result of call ID of run I, in place of every earlier check it covers; output text proves nothing.
pub(super) fn record(thread: &mut Thread, i: usize, id: &str) {
    let Some(entry) = entry(thread, i, id) else { return };

    keep_the_rest(&mut thread.checks, &entry.command);

    let covered: Vec<usize> = (0..thread.checks.len())
        .filter(|&at| covers(&entry.command, &thread.checks[at].command))
        .collect();

    match covered.first() {
        Some(&at) => {
            for &old in covered.iter().rev() {
                thread.checks.remove(old);
            }

            thread.checks.insert(at, entry);
        }
        None if entry.failed => thread.checks.push(entry),
        None => {}
    }
}

/// Of a check with several programs, LATER ran only some: the others stay on it, as they ended then.
fn keep_the_rest(checks: &mut [Check], later: &str) {
    for check in checks {
        let programs: Vec<&str> = check.command.split(" && ").collect();
        let rest: Vec<&str> = programs
            .iter()
            .copied()
            .filter(|program| !covers(later, program))
            .collect();
        if rest.is_empty() || rest.len() == programs.len() {
            continue;
        }

        check.command = rest.join(" && ");

        if check.failed {
            check.detail = "failed, not run again".into();
        }
    }
}

fn entry(thread: &Thread, i: usize, id: &str) -> Option<Check> {
    let Some(Item::Run(run)) = thread.items.get(i) else {
        return None;
    };

    let call = run.calls.iter().find(|call| call.id == id)?;
    let failed = call.ended().failed();
    if !failed && *call.ended() != Ended::Code(0) {
        return None;
    }

    let lines: Vec<String> = call.checks().iter().map(Program::line).collect();

    let detail = match test_counts(call.logged()) {
        Some((passed, red)) if failed && red > 0 => format!("{red} of {} tests failed", passed + red),
        Some((passed, 0)) if !failed => format!("{passed} tests passed"),
        _ if !failed => "passed".into(),
        _ => errors(call),
    };

    Some(Check {
        command: lines.join(" && "),
        detail,
        failed,
        key: run.key,
        item: i,
    })
}

/// `3 errors` of failed CALL, else how it ended: `exit 1`.
fn errors(call: &Call) -> String {
    match causes(call.logged()).len() {
        0 => call.ended().words().unwrap_or_default(),
        1 => "1 error".into(),
        count => format!("{count} errors"),
    }
}

/// LATER tests all EARLIER tested: `cargo test` covers `cargo test --test tidy`, not the other way round.
fn covers(later: &str, earlier: &str) -> bool {
    earlier.split(" && ").all(|old| {
        let words: Vec<&str> = old.split_whitespace().collect();

        later
            .split(" && ")
            .any(|new| new.split_whitespace().all(|word| words.contains(&word)))
    })
}

#[cfg(test)]
#[path = "chat_checks_tests.rs"]
mod tests;
