//! The click targets in a PR's text (the description, a comment): folds, links, copy buttons.

use super::{Act, Merge, Position, Stop, Tab, gh, open_url};

/// The fold of a resolved thread: its whole panel (the comment id: the thread's 1st).
pub(super) const THREAD: usize = usize::MAX;
/// The fold of a comment GitHub hides (outdated, off-topic, …): its text.
pub(super) const HIDDEN: usize = usize::MAX - 1;
/// The description's id among the comments' ids.
pub(super) const DESCRIPTION: u64 = 0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Target {
    /// Fold K of the text of comment ID.
    Fold(u64, usize),
    Link(String),
    Copy(String),
}

impl Tab {
    /// The folds of text ID the reader flipped.
    pub(super) fn toggled(&self, id: u64) -> Vec<usize> {
        self.folds
            .iter()
            .filter(|(text, fold)| *text == id && *fold < HIDDEN)
            .map(|(_, fold)| *fold)
            .collect()
    }

    /// THREAD shows its comments: a resolved one only after the reader opened it (as GitHub).
    pub(super) fn shows(&self, thread: &gh::Thread) -> bool {
        !thread.resolved || self.folds.contains(&(thread.root.id, THREAD))
    }

    /// The reader opened the text of comment ID, one GitHub hides.
    pub(super) fn unhidden(&self, id: u64) -> bool {
        self.folds.contains(&(id, HIDDEN))
    }

    /// The replies of THREAD in view (a resolved thread, closed: 0).
    pub(super) fn replies_shown(&self, thread: &gh::Thread) -> usize {
        if self.shows(thread) { thread.replies.len() } else { 0 }
    }

    fn flip(&mut self, id: u64, fold: usize) {
        if !self.folds.remove(&(id, fold)) {
            self.folds.insert((id, fold));
        }
    }
}

impl Merge {
    /// The target at AT of the last draw.
    pub(super) fn target_at(&self, at: Position) -> Option<Target> {
        self.layout
            .target_hits
            .iter()
            .find(|(rect, _)| rect.contains(at))
            .map(|(_, target)| target.clone())
    }

    /// A click on TARGET.
    pub(super) fn click_target(&mut self, target: Target) -> Act {
        match target {
            Target::Fold(id, fold) => {
                self.tab().map_or_default(|tab| tab.flip(id, fold));
                Act::None
            }
            Target::Link(url) if open_url(&url) => Act::Toast(format!("open {url}")),
            Target::Link(_) => Act::None,
            Target::Copy(text) => {
                crate::infra::clip::copy(&text);
                Act::Toast("copied".into())
            }
        }
    }

    /// Space on STOP: a resolved thread opens / closes, else every fold of the text flips.
    pub(super) fn toggle_folds(&mut self, stop: Stop) -> Act {
        let Some(tab) = self.tab() else {
            return Act::None;
        };

        let Some((id, text, panel)) = folded_text(tab, stop) else {
            return Act::None;
        };

        // the text's rows change: the stop stays in view
        tab.free = false;

        if let Some(fold) = panel {
            tab.flip(id, fold);
            return Act::None;
        }

        if tab.toggled(id).is_empty() {
            tab.folds
                .extend((0..crate::ui::markdown::fold_count(&text)).map(|fold| (id, fold)));
        } else {
            tab.folds.retain(|(other, fold)| *other != id || *fold >= HIDDEN);
        }

        Act::None
    }
}

/// The text STOP is on: its id, the text, the fold of its head row (a resolved thread's panel,
/// the text of a comment GitHub hides).
fn folded_text(tab: &Tab, stop: Stop) -> Option<(u64, String, Option<usize>)> {
    let pr = tab.pr.as_ref()?;

    match stop {
        Stop::Body => Some((DESCRIPTION, pr.body.clone(), None)),
        Stop::Comment(index, position) => {
            let thread = pr.threads.get(index)?;

            let comment = match position {
                0 => &thread.root,
                _ => thread.replies.get(position - 1)?,
            };

            let panel = if thread.resolved && position == 0 {
                Some(THREAD)
            } else {
                (!comment.minimized.is_empty()).then_some(HIDDEN)
            };

            Some((comment.id, comment.body.clone(), panel))
        }
        _ => None,
    }
}
