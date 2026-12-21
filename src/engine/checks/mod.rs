//! Checks: codehead runs the repo's checks itself, the agent's word counts for 0. The evidence
//! ledger holds the exit codes and numbers; the ship gate reads it.
//!
//! - discovery, 0 config: justfile, Makefile, package.json, CI workflows, Cargo.toml,
//!   pyproject.toml, go.mod → candidate commands per kind. The lead confirms them once into
//!   `.codehead/checks.toml` (git-tracked): `thread` op `checks`.
//! - runs: after each agent turn that changed the worktree (on the branch), and on the base
//!   (cached per base commit, in 1 base worktree per repo). Background, lowest CPU + IO priority.
//! - security, 0 config: gitleaks on the lines the branch adds, osv-scanner when a lockfile
//!   differs from the base (only vulnerabilities the base lacks count).
//! - ledger: `threads/<id>/ledger.json`. The changes view shows its row and per-file markers,
//!   the reviewer model gets it, the ship gate blocks on it.
//! - passed: the trees whose checks all passed. `> ship` and the pre-push hook skip them.

use serde::{Deserialize, Serialize};

mod base;
mod config;
mod discovery;
mod gate;
mod ledger;
mod notes;
mod passed;
mod run;
mod security;
mod steps;
mod turn;

pub(crate) use base::commit as base_commit;
pub(crate) use config::Config;
pub(crate) use discovery::{discover, node_exec, node_manager, pick};
pub(crate) use gate::is_test;
pub(crate) use gate::{Gate, add_override, evaluate, pr_section};
pub(crate) use ledger::{Ledger, Marker, Run, State, alive, load, stamp, update as ledger_update};
pub(crate) use notes::{confirm, nudge, red_note, review_section};
pub(crate) use passed::{main as checked_main, record as record_passed, source as passed_source};
pub(crate) use run::{collect_command, foreground, low_priority_in, shell};
pub(crate) use steps::{StepCheck, run_step, step_commands, timeout as step_timeout};
pub(crate) use turn::{after_turn, changed_files};

#[cfg(test)]
pub(crate) use ledger::update as ledger_for_tests;

/// What a check checks. The first 4 come from the repo's commands; secrets and deps are
/// codehead's own scanners.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    #[default]
    Test,
    Lint,
    Types,
    Format,
    Secrets,
    Deps,
}

impl Kind {
    /// The kinds a repo command fills, in ledger order.
    pub(crate) const COMMANDS: [Kind; 4] = [Kind::Test, Kind::Lint, Kind::Types, Kind::Format];

    /// The ledger row's word: `tests ✓ 412`.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Kind::Test => "tests",
            Kind::Lint => "lint",
            Kind::Types => "types",
            Kind::Format => "format",
            Kind::Secrets => "secrets",
            Kind::Deps => "deps",
        }
    }

    /// The key in `checks.toml`.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Kind::Test => "test",
            Kind::Lint => "lint",
            Kind::Types => "types",
            Kind::Format => "format",
            Kind::Secrets => "secrets",
            Kind::Deps => "deps",
        }
    }
}
