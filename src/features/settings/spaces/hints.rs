//! The keys of the help bar per focused row: what enter, `d d` and `r` do there.

use super::editor::{Editor, Row};

type Keys = &'static [(&'static str, &'static str)];

const TYPING: Keys = &[("enter", "apply"), ("esc", "undo edit")];
/// A subscription of 0 space.
const FREE_PAGE: Keys = &[("↑↓", "row"), ("enter", "add to space"), ("esc", "rail")];
const FREE_FORM: Keys = &[("↑↓", "row"), ("enter", "add to space"), ("esc", "cancel")];

impl Editor {
    /// The keys of the focused row. FORM: esc cancels the form (on a page: back to the rail).
    pub(super) fn help(&self, form: bool) -> Keys {
        if self.input.is_some() {
            return TYPING;
        }

        let stop = self.stop();
        let item = self.item_of_list(stop);

        if self.free_at(stop).is_some() {
            return free_keys(form);
        }

        if form {
            form_keys(stop.row, item)
        } else {
            page_keys(stop.row, item)
        }
    }
}

/// A subscription of 0 space: enter adds it. FORM: esc cancels the form.
fn free_keys(form: bool) -> Keys {
    if form { FREE_FORM } else { FREE_PAGE }
}

fn page_keys(row: Row, item: bool) -> Keys {
    match row {
        Row::Color => &[("↑↓", "row"), ("←→", "color"), ("esc", "rail")],
        Row::Folders if item => &[("↑↓", "row"), ("d d", "delete"), ("esc", "rail")],
        Row::Folders => &[("↑↓", "row"), ("enter", "add folder"), ("esc", "rail")],
        Row::Subscriptions if item => &[
            ("↑↓", "row"),
            ("r", "renew sign-in"),
            ("d d", "delete"),
            ("esc", "rail"),
        ],
        Row::Subscriptions => &[("↑↓", "row"), ("enter", "sign in"), ("esc", "rail")],
        Row::Agents | Row::Sandbox => &[("↑↓", "row"), ("esc", "rail")],
        _ => &[("↑↓", "row"), ("enter", "edit"), ("esc", "rail")],
    }
}

fn form_keys(row: Row, item: bool) -> Keys {
    match row {
        Row::Color => &[("↑↓", "row"), ("←→", "color"), ("esc", "cancel")],
        Row::Folders if item => &[("↑↓", "row"), ("d d", "delete"), ("esc", "cancel")],
        Row::Folders => &[("↑↓", "row"), ("enter", "add folder"), ("esc", "cancel")],
        Row::Subscriptions if item => &[
            ("↑↓", "row"),
            ("r", "renew sign-in"),
            ("d d", "delete"),
            ("esc", "cancel"),
        ],
        Row::Subscriptions => &[("↑↓", "row"), ("enter", "sign in"), ("esc", "cancel")],
        Row::Save => &[("↑↓", "row"), ("enter", "save"), ("esc", "cancel")],
        Row::Cancel => &[("↑↓", "row"), ("enter", "cancel")],
        Row::Agents | Row::Sandbox => &[("↑↓", "row"), ("esc", "cancel")],
        _ => &[("↑↓", "row"), ("enter", "edit"), ("esc", "cancel")],
    }
}
