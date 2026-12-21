//! The programs the stand-in saw run (`infra::stand_in`): to the call they ran in.

use super::{Effects, Running, Site};
use crate::engine::store::effect::Ran;
use crate::infra::stand_in::{self, Note};

impl Effects {
    /// What the stand-in saw run during CALL of SITE. A run that fits 2 calls of the agent (a
    /// subagent's tests beside its own) belongs to neither.
    pub(super) fn ran_of(&self, site: &Site, call: &Running) -> Vec<Ran> {
        let Some(dir) = crate::engine::harness::private_temp_of(site.id, &call.agent) else {
            return Vec::new();
        };

        let others: Vec<&Running> = self
            .running
            .values()
            .filter(|other| other.agent == call.agent && !std::ptr::eq(*other, call))
            .collect();
        let all = stand_in::notes_since(&dir.join(super::RAN_NOTES), call.started);

        let fits = |note: &Note| {
            let mine = names(&call.command, note) || others.is_empty();
            let theirs = others
                .iter()
                .any(|other| other.started <= note.started && names(&other.command, note));

            mine && !theirs
        };

        // a `cargo clippy` of a `just check` goes where its `just` goes
        let notes: Vec<&Note> = all
            .iter()
            .filter(|note| outermost(note, &all).is_some_and(fits))
            .collect();

        notes.iter().map(|note| ran(note, &notes)).collect()
    }

    /// A new turn of AGENT: the notes of the last one go.
    pub(super) fn forget_ran(site: &Site, agent: &str) {
        if let Some(dir) = crate::engine::harness::private_temp_of(site.id, agent) {
            let _ = std::fs::remove_file(dir.join(super::RAN_NOTES));
        }
    }
}

/// COMMAND names the program of NOTE as a word.
fn names(command: &str, note: &Note) -> bool {
    let Some(program) = note.words.first() else {
        return false;
    };

    command
        .split(|letter: char| letter.is_whitespace() || ";&|()".contains(letter))
        .any(|word| word == program)
}

/// The run NOTE ran inside of, the outermost the stand-in saw: NOTE itself if none. None: a
/// loop of pids (a pid used again).
fn outermost<'notes>(note: &'notes Note, all: &'notes [Note]) -> Option<&'notes Note> {
    let mut at = note;

    for _ in 0..all.len() {
        let Some(parent) = at.parent.and_then(|pid| all.iter().find(|other| other.pid == pid)) else {
            return Some(at);
        };

        at = parent;
    }

    None
}

fn ran(note: &Note, notes: &[&Note]) -> Ran {
    Ran {
        words: note.words.clone(),
        dir: note.dir.clone(),
        started: note.started,
        ended: note.ended,
        code: note.code,
        inside: note
            .parent
            .and_then(|parent| notes.iter().position(|other| other.pid == parent)),
    }
}

#[cfg(test)]
#[path = "ran_tests.rs"]
mod tests;
