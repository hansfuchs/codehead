//! codehead's OS sandbox of a thread: the policy of its agents, its checks and side jobs, the harnesses' own sandboxes.

mod docker;
mod env_files;
mod git;
mod guards;
mod harness;
mod home;
mod home_scan;
mod hooks;
mod jobs;
mod network;
mod paths;
mod policy;
#[cfg(target_os = "macos")]
mod spotlight;
mod ssh_agent;
mod walls;
mod worktrees;

pub(crate) use harness::{claude_sandbox, codex_sandbox, codex_workspace};
pub(crate) use home_scan::{scan_now, scanned, warm};
pub(crate) use jobs::{commit_identity, for_checks, for_hooks, for_setup, for_side_job};
pub(crate) use paths::{AUTOSTART, HARNESS_PROGRAMS, PROGRAMS, runs_later};
pub(crate) use policy::{blocked_path, of, other_repos};
pub(crate) use walls::{drop_walled_grants, refusal};
// the argument limits test builds a policy from the real $HOME
#[cfg(test)]
pub(crate) use policy::{Inputs, build};
