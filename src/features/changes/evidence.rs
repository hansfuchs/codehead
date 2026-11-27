//! The evidence ledger in the changes view: its row in the summary, the per-file markers, the
//! ship gate before every step that publishes.

use std::time::SystemTime;

use ratatui::style::Style;
use ratatui::text::Span;

use crate::engine::bench;
use crate::engine::checks::{self, Gate, Ledger};
use crate::ui::theme;

use super::{Act, Modal, Ship, Then, View};

/// The thread's ledger as read last, and the file's mtime then.
#[derive(Default)]
pub(super) struct Evidence {
    pub(super) ledger: Option<Ledger>,
    stamp: Option<SystemTime>,
    /// Tests of other features: 0 gate (their views have 0 git checkout, 0 ledger).
    #[cfg(test)]
    pub(super) gate_off: bool,
}

impl Evidence {
    /// Read ID's ledger again when its file moved. True: it changed.
    pub(super) fn refresh(&mut self, id: &str) -> bool {
        let stamp = checks::stamp(id);

        if stamp == self.stamp {
            return false;
        }

        self.stamp = stamp;
        self.ledger = checks::load(id);
        true
    }

    /// ` · tests ✓ 412 · lint ✓ …` for the summary row (empty: 0 ledger).
    pub(super) fn spans(&self) -> Vec<Span<'static>> {
        let Some(ledger) = &self.ledger else { return Vec::new() };
        let row = ledger.row();

        if row.is_empty() {
            return Vec::new();
        }

        let regressed = ledger
            .benches
            .iter()
            .any(|outcome| outcome.state == checks::State::Fail);

        let color = if !ledger.red().is_empty() || regressed {
            theme::pal().error()
        } else if ledger.unconfirmed || ledger.is_running() || ledger.bench_is_running() {
            theme::pal().caution()
        } else {
            theme::pal().success()
        };

        vec![
            Span::styled(" · ", theme::muted()),
            Span::styled(row, Style::default().fg(color)),
        ]
    }

    /// The marker cell of PATH's file row: `✗3` (red findings), empty: none.
    pub(super) fn marker(&self, path: &str) -> Option<String> {
        // markers come only from red checks
        let count = self.ledger.as_ref()?.markers(path).len();

        (count > 0).then(|| format!("✗{count}"))
    }
}

impl Ship {
    /// The step puts the branch in front of others: the ship gate stands before it.
    pub(super) fn publishes(self) -> bool {
        matches!(
            self,
            Ship::Full | Ship::Push | Ship::PushTo | Ship::OpenPr | Ship::AgentPr { .. } | Ship::Merge
        )
    }
}

impl View {
    /// The ship gate now: the ledger, the worktree's tree (git, blocking: only on a ship key),
    /// the unread files, the benches the change makes due (a due one starts now).
    pub(super) fn gate(&mut self) -> (Gate, Option<String>) {
        self.evidence.refresh(&self.id);

        let tree = crate::engine::edits::tree(&self.dir);
        let (read, all) = self.progress();
        let due = bench::due(&self.id, &self.dir).names;
        let items = bench::gate_items(self.evidence.ledger.as_ref(), tree.as_deref(), &due);

        let waiting: Vec<String> = items
            .iter()
            .filter_map(|item| item.strip_prefix("bench due: "))
            .map(String::from)
            .collect();

        if !waiting.is_empty() {
            let _ = bench::request(&self.id, &self.dir, waiting);
        }

        (
            checks::evaluate(self.evidence.ledger.as_ref(), tree.as_deref(), all - read, items),
            tree,
        )
    }

    /// `B`: the benches base vs branch now (the due ones, else every bench).
    pub(super) fn start_bench(&mut self) -> Act {
        match bench::request(&self.id, &self.dir, Vec::new()) {
            Ok(text) | Err(text) => Act::Toast(text),
        }
    }

    /// Ship step STEP behind the gate: blocked → the question; its yes logs the override.
    pub(super) fn gated(&mut self, step: Ship) -> Option<Act> {
        #[cfg(test)]
        if self.evidence.gate_off {
            return None;
        }

        if !step.publishes() || self.pr_src.is_some() || self.commit_src.is_some() {
            return None;
        }

        let (gate, tree) = self.gate();

        if !gate.blocked() {
            return None;
        }

        self.modal_state.modal = Some(Modal::Confirm {
            question: format!("{}. Ship anyway? The override goes into the PR body.", gate.summary()),
            yes: false,
            then: Then::Override(step, gate.items, tree.unwrap_or_default()),
        });

        Some(Act::None)
    }

    /// The PR body's evidence section of this thread.
    pub(super) fn evidence_section(&self) -> String {
        checks::pr_section(&self.id)
    }
}

#[cfg(test)]
#[path = "changes_evidence_tests.rs"]
mod tests;
