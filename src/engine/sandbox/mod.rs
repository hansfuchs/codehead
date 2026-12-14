//! codehead's OS sandbox of a thread: the policy of its agents (`policy::of`), its checks and
//! side jobs, the harnesses' own sandboxes inside it (`harness`).
//!
//! What each rule covers and why:
//!
//! | rule | paths | why |
//! |------|-------|-----|
//! | hide | secrets of $HOME (`infra::sandbox::SECRETS`, `home::home_secrets`), `.env` files, the owner's session sockets, other threads' proxies and ports | 0 read: keys, tokens, a service of the owner |
//! | protect | `.git/config`, hooks, `refs/remotes`, `packed-refs`, `commondir`, `lefthook_remotes::DIR`, each worktree's `worktrees::GUARDED`, `.codehead/` rules, an untracked hooks dir, `paths::AUTOSTART` outside the checkouts, `paths::HARNESS_PROGRAMS` | read only, also inside a write path: it runs as the owner later with 0 diff to show it, or judges the agent. The checkouts' editor, harness and direnv files (`paths::RUNS_LATER`) stay written: `later_guard` names them |
//! | write | the checkouts, the other worktrees of their repos (`worktrees`), temp, caches (`paths::CACHES`), the harness's state | the work itself |
//! | layered | `paths::BUILT_LATER` | written for the sandbox's life only: sources the owner's next build runs |
//! | network | the proxy (`network::network`); strict: the allowlist and `paths::HARNESS_HOSTS` | 0 shared network namespace with the owner |
//! | tools | the 2nd proxy (`network::tools`): strict, less `network::VENDOR_APIS` | the agent's commands never upload to a model API |

mod docker;
mod env_files;
mod git;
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
