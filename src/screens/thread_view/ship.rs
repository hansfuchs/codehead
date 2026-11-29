//! `> ship` and `> compact` of the thread view. Ship: codehead runs the repo's check, stages the
//! changes, drafts the message (side model) and shows it in the changes view; the owner commits.
//! A commit of an open thread compacts its agents above `COMPACT_AT`.

use super::{Msg, Pane, View, json, store};
use crate::domain::ship::Prepared;

/// Context share (%) from which a commit compacts an agent: below it, a compaction (a ~20k-token
/// summary on the agent's model) costs more than its cheaper turns save.
const COMPACT_AT: u64 = 50;

/// Net non-test lines of 1 ship from which the toast asks what they bought: every round of work
/// adds code, 1 that removes as much as it adds keeps the tree its size.
const LINE_BUDGET: u64 = 200;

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

    /// `> undo`: the files back as before the agents' last turn (`engine::undo`); the agent
    /// hears of it at its next turn.
    pub(super) fn undo_turn(&mut self) {
        if !self.thread.busy.is_empty() {
            self.toast("undo: wait for the turn to end");
            return;
        }

        let dir = crate::engine::store::load(&self.id).map_or_else(|| self.cwd.clone(), |thread| thread.work_dir());
        let done = crate::engine::undo::last_turn(&self.id, &dir);

        self.toast(done.unwrap_or_else(|error| format!("undo: {error}")));
    }

    /// TO's next turn after a cache gap at a big context: a hint (the message goes anyway; the
    /// next one can compact or hand off first).
    pub(super) fn hint_cold_cache(&mut self, to: &[String]) {
        let Some(snap) = &self.cost_box.snap else { return };
        let cold = snap.cold(to, crate::engine::now_ms());

        let Some((agent, tokens, idle)) = cold.first() else {
            return;
        };

        self.toast(format!(
            "{agent}: cache cold (idle {idle} min) · this turn re-writes ~{}k tokens · next time `> compact` / `> handoff` first",
            tokens / 1000
        ));
    }

    /// `> ship`: the check, staging and the message draft off the UI thread.
    pub(super) fn ship(&mut self) {
        if !self.thread.busy.is_empty() {
            self.toast("ship: wait for the turn to end");
            return;
        }

        if crate::domain::ship_status::running(&self.id) {
            self.toast("ship: on its way · its row above the prompt: click for details");
            return;
        }

        let Some(thread) = store::load(&self.id) else { return };
        let (dir, id, tx) = (thread.work_dir(), self.id.clone(), self.tx.clone());

        let check = crate::domain::ship::check_command(&dir)
            .map_or_else(|| "0 check".to_string(), |command| format!("`{}`", command.join(" ")));

        crate::domain::ship_status::begin(&self.id, &check);
        self.ship_row.tick();
        self.stream.dirty = true;

        let run = move || {
            let _ = tx.send(Msg::Shipped(crate::domain::ship::prepare(&dir, &id)));
        };

        if cfg!(test) {
            return;
        }

        std::thread::spawn(run);
    }

    /// `> ship` came back: the message into the changes view, or the failures to the agent.
    pub(super) fn shipped(&mut self, result: Result<Prepared, String>) {
        self.ship_row.tick();
        self.stream.dirty = true;

        match result {
            Ok(Prepared::Message { message, lines }) => {
                let message = crate::domain::ship_status::take_message(&self.id).unwrap_or(message);

                self.switch_pane(Pane::Changes);
                self.panes.changes.ship_message(&message);
                let budget = budget_note(lines);

                self.toast(format!(
                    "ship: checks passed · all staged (+{} −{} lines, tests aside){budget} · message drafted · ctrl+⏎ commits",
                    lines.added, lines.removed
                ));
            }
            Ok(Prepared::Failed { command, digest }) => {
                let to = self.default_to().join(", ");

                self.send_prompt(&crate::domain::ship::failure_message(&command, &digest));
                self.toast(format!("ship: `{command}` failed · the failures went to {to}"));
            }
            Err(error) => self.toast(format!("ship: {error} · files staged, 0 message")),
        }
    }

    /// A commit of the changes view ended well: the agents of an open thread at `COMPACT_AT` or
    /// more compact (the cache is warm now), the next phase can hand off.
    pub(super) fn after_commit(&mut self) {
        crate::domain::ship_status::clear(&self.id);
        self.ship_row.tick();
        let open = store::load(&self.id).is_some_and(|thread| thread.state == "open");

        if open {
            self.host("compact", json!({"op": "compact", "min_share": COMPACT_AT}));
        }

        self.toast(format!(
            "committed · agents at {COMPACT_AT} %+ context compact · next phase: `> handoff`"
        ));
    }
}

/// The toast's note on a ship over `LINE_BUDGET` net new lines; else empty.
fn budget_note(lines: crate::domain::ship::Lines) -> String {
    if lines.added.saturating_sub(lines.removed) > LINE_BUDGET {
        format!(" · over {LINE_BUDGET} new lines: say in the message what they bought")
    } else {
        String::new()
    }
}

#[cfg(test)]
#[path = "thread_view_ship_tests.rs"]
mod tests;
