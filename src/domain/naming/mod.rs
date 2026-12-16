//! Naming (the agents' `set_title`): title `area: outcome`, branch `<kind>/<area>-<slug>`. Kind
//! and area of a thread: from its branch / title (thread list filters `kind:fix`, `area:menu`).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// COUNT of NOUN: `1 file`, `0 files`, `3 files`.
pub(crate) fn counted(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

/// Kinds of work: the branch prefix of an agent-named branch.
pub(crate) const KINDS: &[&str] = &[
    "feat", "fix", "refactor", "perf", "docs", "test", "chore", "style", "ci", "build",
];

/// Words that name no outcome: 0 title of only these.
const VAGUE: &[&str] = &[
    "misc",
    "misc.",
    "improvements",
    "improvement",
    "changes",
    "updates",
    "update",
    "fixes",
    "stuff",
    "wip",
    "work",
    "various",
    "tweaks",
    "cleanup",
    "more",
];

/// The system prompt block on naming for thread T.
pub(crate) fn prompt(thread: &crate::engine::store::Thread) -> String {
    let mut text = String::from(
        "\n\n# Naming\n\
Name the thread (`thread` op title) after what it does: after your 1st turn's work, again when the work changes direction. \
Title: `area: outcome`, imperative, e.g. `menu: live quick commands`; never vague (`misc. improvements #8`).",
    );

    if thread.worktree.is_some() {
        let _ = write!(
            text,
            " Branch (this thread's worktree only): `<kind>/<area>-<slug>`, e.g. `feat/menu-live-commands`; codehead renames it, also on the remote."
        );
    }

    if thread.owner_choices.title_set {
        text.push_str(" The owner wrote the title: it stays; op title still names the branch.");
    }

    text
}

#[cfg(test)]
#[path = "naming_tests.rs"]
mod tests;

mod branches;
pub(crate) use branches::*;
