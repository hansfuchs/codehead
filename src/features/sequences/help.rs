use super::{Focus, SequencesTab, Sub, sequences::Kind};

impl SequencesTab {
    pub(crate) fn help(&self) -> &'static [(&'static str, &'static str)] {
        help_sequences_tab(self)
    }
}

fn help_sequences_tab(state: &SequencesTab) -> &'static [(&'static str, &'static str)] {
    if state.ask.is_some() {
        return &[("enter", "ok"), ("esc", "cancel")];
    }

    if state.picker.is_some() {
        return &[
            ("type", "a kind, a step, or a one-off"),
            ("↑↓", "move"),
            ("enter", "add below"),
            ("esc", "close"),
        ];
    }

    if state.target.is_some() {
        return &[("↑↓", "pick the target step"), ("enter", "ok"), ("esc", "cancel")];
    }

    if state.filtering {
        return &[("type", "search"), ("enter", "done"), ("esc", "clear")];
    }

    match state.focus {
        Focus::List if state.armed => &[("d", "again: delete"), ("any key", "keep")],
        Focus::List if state.sub == Sub::Sequences => SEQUENCE_LIST_HELP,
        Focus::List => STEP_LIST_HELP,
        Focus::Rail if state.armed => &[("d", "again: remove the step"), ("any key", "keep")],
        Focus::Rail if cursor_kind(state) != Kind::Agent => KIND_RAIL_HELP,
        Focus::Rail => RAIL_HELP,
        Focus::Editor => EDITOR_HELP,
    }
}

const SEQUENCE_LIST_HELP: &[(&str, &str)] = &[
    ("↑↓", "move"),
    ("enter", "rail"),
    ("←→", "steps"),
    ("n", "new"),
    ("D", "duplicate"),
    ("R", "rename"),
    ("d d", "delete"),
    ("r", "read again"),
    ("ctrl+d", "reset"),
    ("m", "user ↔ repo"),
    ("ctrl+f", "search"),
];
const STEP_LIST_HELP: &[(&str, &str)] = &[
    ("↑↓", "move"),
    ("enter", "edit"),
    ("←→", "sequences"),
    ("n", "new"),
    ("D", "duplicate"),
    ("R", "rename"),
    ("d d", "delete"),
    ("r", "read again"),
    ("ctrl+d", "reset"),
    ("ctrl+f", "search"),
];
const RAIL_HELP: &[(&str, &str)] = &[
    ("a", "add"),
    ("enter", "edit"),
    ("J K", "move"),
    ("d d", "remove"),
    ("g", "gate"),
    ("o / O", "outcome / clear"),
    ("L", "loop"),
    ("+ -", "max"),
    ("s", "save as step"),
    ("esc", "list"),
];
/// A check, an if, a gate or an action under the cursor: enter edits its fields; the agent-step
/// keys (gate, outcome, loop, save) do not apply.
const KIND_RAIL_HELP: &[(&str, &str)] = &[
    ("a", "add"),
    ("enter", "edit its fields"),
    ("J K", "move"),
    ("d d", "remove"),
    ("esc", "list"),
];
const EDITOR_HELP: &[(&str, &str)] = &[
    ("ctrl+g", "gate"),
    ("ctrl+f", "fork shared → one-off"),
    ("#", "shortcuts"),
    ("ctrl+s", "save"),
    ("esc", "close"),
];

fn cursor_kind(state: &SequencesTab) -> Kind {
    state
        .sequence
        .as_ref()
        .and_then(|sequence| sequence.steps.get(state.node))
        .map_or(Kind::Agent, |node| node.kinds.kind_of())
}
