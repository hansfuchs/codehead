//! `sandbox` (thread view) → 1 row per agent of the thread + `all agents`: the row's agent leaves
//! this thread's sandbox, or (outside already) goes back in. The view runs it (`Action::Sandbox`).

use super::{Action, Command, Level, Pos, TextArea, UnicodeWidthStr};

/// The label of the row after the agents.
pub(super) const ALL: &str = "all agents";

/// Where an agent of the thread runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SandboxState {
    Inside,
    /// Out of the sandbox for this thread (`>sandbox`).
    Outside,
    /// 0 sandbox anyway: its profile (`sandbox = "off"`) or the setting.
    Off,
    /// 0 sandbox on a thread of a space, 2+ spaces: it sees the other spaces, it starts once
    /// the owner confirms it here (wall 7).
    Unconfirmed,
}

/// An agent of the thread in `sandbox`: its name, where it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SandboxRow {
    pub name: String,
    pub state: SandboxState,
}

/// The names of the `sandbox` rows: the agents, then `all agents`.
pub(super) fn names(command: &Command) -> Vec<(usize, &str)> {
    command
        .agents
        .iter()
        .map(|row| row.name.as_str())
        .chain([ALL])
        .enumerate()
        .collect()
}

/// Row I of `sandbox`: its label, its detail (where the agent runs now).
pub(super) fn row(i: usize, command: &Command) -> (String, String) {
    let Some(agent) = command.agents.get(i) else {
        let outside = command
            .agents
            .iter()
            .filter(|row| !matches!(row.state, SandboxState::Inside | SandboxState::Unconfirmed))
            .count();

        return (
            ALL.to_string(),
            format!("{outside} of {} outside", command.agents.len()),
        );
    };

    let detail = match agent.state {
        SandboxState::Inside => "sandboxed",
        SandboxState::Outside => "outside",
        SandboxState::Off => "0 sandbox: profile / setting",
        SandboxState::Unconfirmed => "0 sandbox · other spaces visible: enter confirms",
    };

    (agent.name.clone(), detail.to_string())
}

/// The dropdown's width: its widest row.
pub(super) fn width(command: &Command) -> usize {
    (0..=command.agents.len())
        .map(|i| {
            let (label, detail) = self::row(i, command);

            label.width() + detail.width()
        })
        .max()
        .unwrap_or(0)
        + 8
}

/// The current row picked: the `>text` goes, the view runs it.
pub(super) fn pick(input: &mut TextArea, at: Pos, query: &str, command: &mut Command) {
    let Some(&i) = super::menu(Level::Sandbox, query, command).get(command.cursor[1]) else {
        return;
    };

    let agent = (i < command.agents.len()).then_some(i);

    input.replace_to_cursor(at, "");
    super::reset(command);
    command.action = Some(Action::Sandbox(agent));
}
