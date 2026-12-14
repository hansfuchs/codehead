use super::{Focus, Mode, ThreadList};

impl ThreadList {
    /// Foot hints of the list.
    pub(crate) fn hints(&self) -> Vec<(&'static str, &'static str)> {
        hints_thread_list(self)
    }
}

fn hints_thread_list(state: &ThreadList) -> Vec<(&'static str, &'static str)> {
    if state.form.is_some() {
        return vec![
            ("↑↓", "field"),
            ("←→", "repo"),
            ("space", "toggle"),
            ("ctrl+s", "save"),
            ("esc", "cancel"),
        ];
    }

    if state.job_state.pending.is_some() {
        return vec![("enter / y", "yes"), ("esc", "no")];
    }

    if state.job_state.actions.is_some() {
        return vec![
            ("↑↓", "move"),
            ("enter", "run"),
            ("letter", "its action"),
            ("esc", "close"),
        ];
    }

    match (state.mode, state.focus) {
        (Mode::Switch, Focus::List) => vec![
            ("type", "filter"),
            ("←→", "repo"),
            ("↑↓", "move"),
            ("space", "select"),
            ("enter", "open"),
            ("ctrl+.", "actions"),
        ],
        (Mode::Manage, Focus::List) => vec![
            ("space", "select"),
            ("a", "archive"),
            ("u", "unarchive"),
            ("o / s", "mark open / shipped"),
            ("e", "edit"),
            ("d", "delete"),
            ("ctrl+.", "actions"),
        ],
        (_, focus) => header_hints(state, focus),
    }
}

/// Hints of the header rows above the list: repos, views (row `show`), space, status.
fn header_hints(state: &ThreadList, focus: Focus) -> Vec<(&'static str, &'static str)> {
    match focus {
        Focus::Repos => vec![("←→", "repo"), ("↓", "show"), ("↑", "tabs")],
        Focus::Views => vec![
            ("←→", "view"),
            ("↑", "repos"),
            (
                "↓",
                match state.below_views() {
                    Focus::Space => "space",
                    Focus::Status => "status",
                    _ => "list",
                },
            ),
        ],
        Focus::Space => vec![
            ("←→", "space"),
            ("↑", "show"),
            ("↓", if state.has_stats() { "status" } else { "list" }),
        ],
        Focus::Status | Focus::List => vec![
            ("←→", "status"),
            ("↑", if state.has_spaces() { "space" } else { "show" }),
            ("↓", "list"),
        ],
    }
}
