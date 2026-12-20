//! The row under the editor: what the agents do to its files, in 1 sentence.

use std::path::Path;
use std::time::Instant;

use super::locks::Locks;
use super::turns::{Held, Turn, Why};
use crate::domain::naming::counted;

/// The most chars of a command that runs.
const COMMAND: usize = 28;

/// The live view over the owner's editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Live {
    Off,
    /// Until the 1st edit.
    Waits,
    Shows,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Words {
    pub agent: String,
    pub text: String,
    pub hint: String,
    /// It waits for the owner: shown at once.
    pub asks: bool,
    pub live: Live,
}

/// What the row says about ROOT; None: 0 agent has anything to do with its files.
pub(super) fn words(locks: &Locks, root: &Path, live: Live, now: Instant) -> Option<Words> {
    let turns: Vec<&Turn> = locks
        .turns
        .iter()
        .filter(|turn| turn.concerns(root) && (live != Live::Off || !turn.files.is_empty()))
        .collect();

    if let Some((turn, held, ask)) = locks.ask(root) {
        return Some(Words {
            agent: turn.who.agent.clone(),
            text: format!("needs {} · {}{}", name(&held.file), reason(ask.why), more(turns.len())),
            hint: if ask.why == Why::Busy {
                String::new()
            } else {
                format!("ctrl+enter: {}", yes(ask.why))
            },
            asks: true,
            live,
        });
    }

    let first = *turns.iter().max_by_key(|turn| (turn.ended.is_none(), latest(turn)))?;

    let text = if live == Live::Waits && first.sum().0 == 0 && first.ended.is_none() {
        "reads · its edits will show here".into()
    } else if turns.len() > 1 && first.ended.is_some() && first.missed().is_none() {
        let files = turns.iter().map(|turn| turn.sum().0).sum();

        format!("and {} more are done · {}", turns.len() - 1, counted(files, "file"))
    } else {
        format!("{}{}", state(first, now), more(turns.len()))
    };

    Some(Words {
        agent: first.who.agent.clone(),
        text,
        hint: hint(live, turns.iter().any(|turn| turn.ended.is_none())),
        asks: false,
        live,
    })
}

fn hint(live: Live, running: bool) -> String {
    let threads = format!("{}: threads", crate::infra::config::sidebar_key().label);
    let back = "enter: open here · type: back to your line";

    match live {
        Live::Off if running => format!("alt+w: watch · {threads}"),
        Live::Off => threads,
        Live::Waits => format!("type: stay here · {threads}"),
        Live::Shows if running => format!("esc: stop · {back}"),
        Live::Shows => format!("esc: back · {back}"),
    }
}

fn more(turns: usize) -> String {
    if turns > 1 {
        format!(" · +{}", turns - 1)
    } else {
        String::new()
    }
}

fn latest(turn: &Turn) -> Option<Instant> {
    turn.files
        .iter()
        .filter_map(|held| held.change.as_ref())
        .map(|change| change.at)
        .max()
}

fn state(turn: &Turn, now: Instant) -> String {
    if let Some(file) = turn.missed() {
        return format!("stopped: it needed {}", name(file));
    }

    let (files, added, removed) = turn.sum();

    if turn.ended.is_some() {
        let how = if turn.stopped { "stopped" } else { "is done" };

        return format!("{how} · {} +{added} −{removed}", counted(files, "file"));
    }

    if let Some(what) = turn.runs(now) {
        let what: String = what.chars().take(COMMAND).collect();

        return format!("runs {what} · files open");
    }

    let locked = turn
        .files
        .iter()
        .filter(|held| held.locked())
        .max_by_key(|held| held.since);
    let Some(held) = locked.or_else(|| last_changed(turn)) else {
        return "works".into();
    };

    let verb = if held.locked() { "writes" } else { "wrote" };
    let file = name(&held.file);

    if held.change.is_none() {
        return format!("{verb} {file}");
    }

    format!("{verb} {file} · +{} −{} so far", held.added, held.removed)
}

fn last_changed(turn: &Turn) -> Option<&Held> {
    turn.files
        .iter()
        .filter(|held| held.change.is_some())
        .max_by_key(|held| held.change.as_ref().map(|change| change.at))
}

pub(super) fn name(file: &Path) -> String {
    file.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn reason(why: Why) -> &'static str {
    match why {
        Why::Unsaved => "it has unsaved edits",
        Why::Here => "your cursor is in it",
        Why::Busy => "press esc in your editor",
        Why::Spent => "2 minutes are over",
    }
}

/// What ctrl+enter does.
pub(super) fn yes(why: Why) -> &'static str {
    if why == Why::Unsaved { "save, go on" } else { "go on" }
}

#[cfg(test)]
#[path = "code_row_tests.rs"]
mod tests;
