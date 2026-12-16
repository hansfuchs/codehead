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
        let mut hints = vec![("↑↓", "move"), ("enter", "run"), ("esc", "close")];

        // the sidebar's list: letters filter there, its menu teaches none
        if state.mode == Mode::Manage {
            hints.insert(2, ("letter", "its action"));
        }

        return hints;
    }

    match (state.mode, state.focus) {
        (Mode::Switch, Focus::List) => {
            let mut hints = vec![
                ("type", "filter"),
                ("↑↓", "move"),
                ("space", "select"),
                ("enter", "open"),
                ("ctrl+.", "actions"),
            ];

            if state.has_repos() {
                hints.insert(1, ("←→", "repo"));
            }

            hints
        }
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
            ("↑", if state.has_repos() { "repos" } else { "tabs" }),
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
