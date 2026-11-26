//! `> ship` and `> compact` of the thread view. Ship: codehead runs the repo's check, stages the
//! changes, drafts the message (side model) and shows it in the changes view; the owner commits.
//! A commit of an open thread compacts its agents above `COMPACT_AT`.

use super::{Msg, Pane, View, json, store};
use crate::domain::ship::Prepared;

/// Context share (%) from which a commit compacts an agent: below it, a compaction (a ~20k-token
/// summary on the agent's model) costs more than its cheaper turns save.
const COMPACT_AT: u64 = 50;

impl View {
    /// `> compact`: every idle agent of the thread.
    pub(super) fn compact_sessions(&mut self) {
        if !self.thread.busy.is_empty() {
            self.toast("compact: wait for the turn to end");
            return;
        }

        self.host("compact", json!({"op": "compact"}));
        self.toast("compact: the agents' contexts shrink…");
    }

    /// `> ship`: the check, staging and the message draft off the UI thread.
    pub(super) fn ship(&mut self) {
        if !self.thread.busy.is_empty() {
            self.toast("ship: wait for the turn to end");
            return;
        }

        if self.shipping {
            self.toast("ship: on its way");
            return;
        }

        let Some(thread) = store::load(&self.id) else { return };
        let (dir, id, tx) = (thread.work_dir(), self.id.clone(), self.tx.clone());
        let model = crate::infra::config::side_model("claude").unwrap_or_else(|| "haiku".into());

        self.shipping = true;
        self.toast("ship: checks run…");

        let run = move || {
            let _ = tx.send(Msg::Shipped(crate::domain::ship::prepare(&dir, &id, &model)));
        };

        if cfg!(test) {
            return;
        }

        std::thread::spawn(run);
    }

    /// `> ship` came back: the message into the changes view, or the failures to the agent.
    pub(super) fn shipped(&mut self, result: Result<Prepared, String>) {
        self.shipping = false;

        match result {
            Ok(Prepared::Message(message)) => {
                self.switch_pane(Pane::Changes);
                self.panes.changes.ship_message(&message);
                self.toast("ship: checks passed · all staged · message drafted · enter commits");
            }
            Ok(Prepared::Failed { command, digest }) => {
                let to = self.default_to().join(", ");

                self.send_prompt(&crate::domain::ship::failure_message(&command, &digest));
                self.toast(format!("ship: `{command}` failed · the failures went to {to}"));
            }
            Err(error) => self.toast(format!("ship: {error}")),
        }
    }

    /// A commit of the changes view ended well: the agents of an open thread at `COMPACT_AT` or
    /// more compact (the cache is warm now), the next phase can hand off.
    pub(super) fn after_commit(&mut self) {
        let open = store::load(&self.id).is_some_and(|thread| thread.state == "open");

        if open {
            self.host("compact", json!({"op": "compact", "min_share": COMPACT_AT}));
        }

        self.toast(format!(
            "committed · agents at {COMPACT_AT} %+ context compact · next phase: `> handoff`"
        ));
    }
}

#[cfg(test)]
#[path = "thread_view_ship_tests.rs"]
mod tests;
