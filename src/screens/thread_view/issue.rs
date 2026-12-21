//! The thread's tracker issue: on open, a background poll (status back, new comments). New
//! comments show as a muted row; ctrl+. sends them to the lead or dismisses them. 0 auto-prompt.

use super::{Msg, View};
use crate::domain::issues::{self, Poll};

/// Quick menu ids of the issue comment actions.
pub(super) const ISSUE_SEND: usize = 20;
pub(super) const ISSUE_DISMISS: usize = 21;
/// The plan-limit offer (ctrl+. in the prompt): the offered agent takes over.
pub(super) const LIMIT_REPLACE: usize = 22;
/// Agent I of the thread does not go on after its usage limit: `RESUME_OFF` + I.
pub(super) const RESUME_OFF: usize = 40;

impl View {
    /// The issue of the thread's chain polled off the UI thread (0 issue: 0 message).
    pub(super) fn poll_issue(&self) {
        let id = self.id.clone();
        let tx = self.tx.clone();

        std::thread::spawn(move || send_poll(&id, &tx));
    }

    /// A poll in: the tracker's move as a toast, new comments as a muted row.
    pub(super) fn take_issue(&mut self, poll: Poll) {
        if let Some(phase) = poll.moved {
            self.toast(format!("{}: {}", poll.label, phase.label()));
        } else if let Some(error) = &poll.error {
            self.toast(format!("{}: {error}", poll.label));
        }

        self.issue = Some(poll);
        self.issue_note();
    }

    /// The muted row of the issue's new comments (again after the chat is built anew).
    pub(super) fn issue_note(&mut self) {
        let Some(poll) = self.issue.as_ref().filter(|poll| !poll.comments.is_empty()) else {
            return;
        };

        let count = poll.comments.len();
        let text = format!(
            "{}: {count} new comment{} · ctrl+.: send to the lead / dismiss",
            poll.label,
            if count == 1 { "" } else { "s" }
        );

        self.thread
            .add(crate::features::chat::Item::Note(crate::features::chat::Note::line(
                "", text,
            )));
        self.stream.dirty = true;
    }

    /// The context menu items (ctrl+. in the prompt) of the issue's new comments: send, dismiss.
    pub(super) fn issue_items(&self) -> Vec<crate::ui::context_menu::Item<super::Ctx>> {
        use crate::ui::context_menu::Item;

        let Some(poll) = self.issue.as_ref().filter(|poll| !poll.comments.is_empty()) else {
            return Vec::new();
        };

        vec![
            Item::new(
                format!("{}: send the new comments to the lead", poll.label),
                "",
                super::Ctx::Menu(ISSUE_SEND),
            ),
            Item::new(
                format!("{}: dismiss the new comments", poll.label),
                "",
                super::Ctx::Menu(ISSUE_DISMISS),
            ),
        ]
    }

    /// The new comments: to the lead as an owner message (SEND), else dismissed. Either way: seen,
    /// their row goes.
    pub(super) fn settle_issue_comments(&mut self, send: bool) {
        let Some(poll) = self.issue.as_mut() else {
            return;
        };

        let comments = std::mem::take(&mut poll.comments);
        if comments.is_empty() {
            return;
        }

        let ids: Vec<String> = comments.iter().map(|comment| comment.id.clone()).collect();
        let text = issues::comments_prompt(&poll.label, &comments);
        let (chain, label) = (poll.chain.clone(), poll.label.clone());

        self.thread.items.retain(|item| {
            !matches!(item, crate::features::chat::Item::Note(note) if note.head.starts_with(&format!("{label}: ")) && note.head.contains(" new comment"))
        });

        self.stream.dirty = true;

        if send {
            self.send_prompt(&text);
        }

        issues::mark_seen(&chain, &ids);
    }
}

/// The poll of thread ID's issue to the view (blocking: tracker + forge calls).
fn send_poll(id: &str, tx: &crate::infra::bus::Tx<Msg>) {
    let Some(poll) = crate::engine::store::load(id).and_then(|thread| issues::poll(&thread)) else {
        return;
    };

    let _ = tx.send(Msg::Issue(Box::new(poll)));
}

#[cfg(test)]
#[path = "thread_view_issue_tests.rs"]
mod tests;
