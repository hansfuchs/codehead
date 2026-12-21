//! The checks on an agent's turn that keep their notes in the edits record: density, comments.

use std::path::Path;

use super::{State, Steps, load, save};

pub(super) fn checks_on() -> bool {
    crate::infra::config::density() != crate::engine::density::Mode::Off
        || crate::infra::config::comments() != crate::engine::comments::Mode::Off
}

/// The density check on AGENT's turn up to END; mode fix moves END to the fixed tree.
pub(super) fn density_check(state: &mut State, dir: &Path, agent: &str, end: &mut String) {
    let density = crate::infra::config::density();
    let Some(note) = state
        .start
        .get(agent)
        .and_then(|start| crate::engine::density::after_turn(dir, start, end, density))
    else {
        return;
    };

    if density == crate::engine::density::Mode::Fix
        && let Some(fixed) = super::tree(dir)
    {
        *end = fixed;
    }

    state.density.insert(agent.to_string(), note);
}

/// The comments check on AGENT's turn up to tree END: the owner's line.
pub(super) fn comments_check(state: &mut State, dir: &Path, agent: &str, end: &str, steps: &Steps) -> Option<String> {
    let from = state.start.get(agent)?;
    let turn = crate::engine::comments::Turn {
        dir,
        from,
        to: end,
        agent,
        own: steps.added_lines(),
    };

    crate::engine::comments::after_turn(&turn, &mut state.comments, crate::infra::config::comments())
}

/// The comments note of AGENT's last turns, once (`turn_end`).
pub(crate) fn take_comments(id: &str, agent: &str) -> Option<String> {
    let mut state = load(id);
    let note = state.comments.take_note(agent)?;

    save(id, &state);
    Some(note)
}

/// The density note of AGENT's last turn, once (`turn_end`).
pub(crate) fn take_density(id: &str, agent: &str) -> Option<String> {
    let mut state = load(id);
    let note = state.density.remove(agent)?;

    save(id, &state);
    Some(note)
}
