//! Host code that reads or writes paths an agent can shape (a checkout, a check's output): every
//! file call there goes through `infra::agent_files` (regular files only, 0 symlink, size caps).
//! A call on codehead's own files says so in a `// host file: why` comment right above it.

use crate::{Finding, Source};

/// The code that handles checkouts, check output and the answers of sandboxed side jobs.
const SCOPE: [&str; 6] = [
    "src/engine/checks/",
    "src/domain/changes/",
    "src/engine/edits/",
    "src/engine/side_jobs/",
    "src/engine/undo.rs",
    "src/infra/worktree_setup.rs",
];

/// File calls that follow a symlink or block on a FIFO (`fs::` also after `use std::fs`).
const RAW: [&str; 9] = [
    "fs::read(",
    "fs::read_to_string(",
    "fs::write(",
    "fs::copy(",
    "fs::rename(",
    "File::open(",
    "File::create(",
    "File::options(",
    "OpenOptions::new(",
];

/// Code where a `temp_dir()` is no host temp file: test fixtures, the perf suite, the sandbox
/// policy and its hidden paths (they name the temp dirs a sandbox gets or loses).
const TEMP_FREE: [&str; 4] = [
    "src/perf/",
    "src/infra/fixture.rs",
    "src/engine/sandbox/policy.rs",
    "src/infra/sandbox/hidden.rs",
];

/// A shared temp dir by call or by name.
const TEMP_CALLS: [&str; 3] = ["env::temp_dir", "\"/tmp", "\"/var/tmp"];

/// Lines above a call its `// host file:` comment may stand on.
const MARK_REACH: usize = 3;

pub(crate) fn check(source: &Source) -> Vec<Finding> {
    let path = source.path.to_string_lossy();
    let test = path.ends_with("_tests.rs");

    if test || !SCOPE.iter().any(|scope| path.starts_with(scope)) {
        return Vec::new();
    }

    unmarked(source, &RAW, "// host file:")
        .into_iter()
        .map(|line| {
            source.finding(
                line,
                "a raw file call on a path an agent can shape: use `infra::agent_files`, or say \
                 why it is codehead's own file in a `// host file:` comment above it",
            )
        })
        .collect()
}

/// `temp_dir()` in host code: `/tmp` is the agents' too, a guessed name there takes a planted
/// link. Host temp files go to `engine::host_temp` (the run dir); any other use says why in a
/// `// temp dir:` comment above it.
pub(crate) fn temp_check(source: &Source) -> Vec<Finding> {
    let path = source.path.to_string_lossy();
    let test = path.ends_with("_tests.rs");

    if test || !path.starts_with("src/") || TEMP_FREE.iter().any(|free| path.starts_with(free)) {
        return Vec::new();
    }

    unmarked(source, &TEMP_CALLS, "// temp dir:")
        .into_iter()
        .map(|line| {
            source.finding(
                line,
                "a shared temp dir (`temp_dir()`, \"/tmp\") in host code: use `engine::host_temp`, or say why in a `// temp dir:` \
                 comment above it",
            )
        })
        .collect()
}

/// The 1-based lines of SOURCE with 1 of CALLS and 0 MARK on it or up to `MARK_REACH` lines above.
fn unmarked(source: &Source, calls: &[&str], mark: &str) -> Vec<usize> {
    let lines = source.lines();

    lines
        .iter()
        .enumerate()
        .filter(|(_, line)| !line.trim_start().starts_with("//") && calls.iter().any(|call| line.contains(call)))
        .filter(|(index, _)| {
            let from = index.saturating_sub(MARK_REACH);

            !lines[from..=*index].iter().any(|line| line.contains(mark))
        })
        .map(|(index, _)| index + 1)
        .collect()
}
