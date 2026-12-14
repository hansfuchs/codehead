//! A changes-view commit and the repo's commit hooks: the hooks run in the OS sandbox
//! (`engine::sandbox::for_hooks`, `git hook run`), the commit itself as the owner with 0 hook.
//! A hook runs what the agent wrote (`package.json` scripts, a linter config), never as the owner.

use std::path::Path;
use std::process::Command;

use crate::infra::git::GIT_MAX;

/// The hooks of a commit, in git's order: before the commit, then after it.
const BEFORE: [&str; 3] = ["pre-commit", "prepare-commit-msg", "commit-msg"];
const AFTER: &str = "post-commit";

/// Max. bytes of a commit message read back after the hooks.
const MESSAGE_MAX: u64 = 1024 * 1024;

/// Commit the staged files of DIR with MESSAGE, the hooks sandboxed. Sandbox off: a plain
/// `git commit` (its hooks as the owner set them up). On but 0 OS sandbox here: refused.
pub(crate) fn commit(dir: &Path, message: &str) -> Result<String, String> {
    conflict_markers(dir)?;

    match crate::engine::sandbox::for_hooks(dir) {
        Ok(None) => owner_commit(dir, &["commit", "-q", "-F", "-"], message.as_bytes()).map(|_| String::new()),
        Ok(Some((backend, policy))) => {
            let exe = crate::engine::build::agent_exe();

            commit_with(dir, message, |program| {
                crate::infra::sandbox::command(&backend, &policy, program, dir, &exe)
            })
        }
        Err(why) => Err(format!(
            "0 OS sandbox for the repo's commit hooks ({why}): commit in a terminal, or sandbox = \"off\""
        )),
    }
}

/// Err: the staged files of DIR hold conflict markers. `git add -A` stages a file an agent's
/// `git apply -3` left unmerged, and `git commit` refuses unmerged entries only, never markers.
fn conflict_markers(dir: &Path) -> Result<(), String> {
    // exit 2 on any finding (whitespace too): stdout holds them
    let finished = crate::infra::git::finished(dir, &["diff", "--cached", "--check"], &[], None, GIT_MAX)?;
    let stdout = String::from_utf8_lossy(&finished.stdout);
    let mut paths: Vec<&str> = stdout
        .lines()
        .filter_map(|line| line.strip_suffix(": leftover conflict marker")?.rsplit_once(':'))
        .map(|(path, _)| path)
        .collect();

    paths.dedup();

    if paths.is_empty() {
        return Ok(());
    }

    Err(format!(
        "staged conflict markers in: {}. Resolve them, or set conflict-marker-size in .gitattributes",
        paths.join(", ")
    ))
}

/// The commit of MESSAGE in DIR: each hook through WRAP (`git` in the sandbox), the commit with
/// `core.hooksPath` on an empty dir. A failed hook before the commit stops it (its output: Err).
pub(crate) fn commit_with(dir: &Path, message: &str, wrap: impl Fn(&str) -> Command) -> Result<String, String> {
    let git_dir =
        crate::infra::git::line(dir, &["rev-parse", "--path-format=absolute", "--git-dir"]).ok_or("0 git dir")?;
    let file = format!("{git_dir}/COMMIT_EDITMSG");

    // the agent writes the git dir: a symlink there would take the message elsewhere
    crate::infra::agent_files::write_inside(Path::new(&git_dir), "COMMIT_EDITMSG", message.as_bytes())?;

    let staged = || crate::infra::git::line(dir, &["write-tree"]);
    let before = staged();

    for hook in BEFORE {
        let args: &[&str] = match hook {
            "prepare-commit-msg" => &[&file, "message"],
            "commit-msg" => &[&file],
            _ => &[],
        };

        run_hook(dir, hook, args, &wrap)?;
    }

    let no_hooks = crate::engine::data_dir().join("no-hooks");

    std::fs::create_dir_all(&no_hooks).map_err(|error| error.to_string())?;
    let hooks_off = format!("core.hooksPath={}", no_hooks.display());

    // the hooks may edit the message; a hook or agent may also swap it for a link to a key: the
    // owner's git reads it from stdin, a regular file only
    let edited = crate::infra::agent_files::read_capped(Path::new(&git_dir), "COMMIT_EDITMSG", MESSAGE_MAX)
        .ok_or("COMMIT_EDITMSG is no regular file after the hooks: commit refused")?;

    owner_commit(dir, &["-c", &hooks_off, "commit", "-q", "-F", "-"], &edited)?;

    // after the commit: its result counts for 0 (git's own post-commit too)
    let _ = run_hook(dir, AFTER, &[], &wrap);

    // a hook that staged files (a formatter): the owner sees the commit is not what was read
    let after = crate::infra::git::line(dir, &["rev-parse", "HEAD^{tree}"]);
    if before.is_some() && before != after {
        return Ok("committed · the hooks changed the staged files: read the commit".into());
    }

    Ok(String::new())
}

/// The owner's git ARGS in DIR, MESSAGE on stdin, as the space of DIR's thread (its
/// `user.email`; 0 space: the owner's own).
fn owner_commit(dir: &Path, args: &[&str], message: &[u8]) -> Result<String, String> {
    let identity = crate::engine::sandbox::commit_identity(dir);
    let mut all: Vec<&str> = identity.iter().map(String::as_str).collect();

    all.extend(args);
    crate::infra::git::run(dir, &all, None, Some(message))
}

/// `git hook run --ignore-missing HOOK -- ARGS` in DIR through WRAP. Err: it failed (its output).
fn run_hook(dir: &Path, hook: &str, args: &[&str], wrap: &impl Fn(&str) -> Command) -> Result<(), String> {
    let mut command = wrap("git");

    command
        .current_dir(dir)
        .args(["hook", "run", "--ignore-missing", hook, "--"])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0");

    let finished = crate::infra::process::run(command, None, GIT_MAX).map_err(|error| format!("{hook}: {error}"))?;
    if finished.success() {
        return Ok(());
    }

    let output = format!(
        "{}{}",
        String::from_utf8_lossy(&finished.stdout),
        String::from_utf8_lossy(&finished.stderr)
    );

    Err(format!("{hook} hook failed (sandboxed):\n{}", output.trim()))
}

#[cfg(test)]
#[path = "commit_hooks_tests.rs"]
mod tests;
