//! git reads of codehead: the real git (never a codehead shim on PATH), 0 stdin, 0 prompt. And
//! the guards of every git codehead runs: an agent writes its checkout (a nested repo, a gitlink),
//! so codehead's own `git status` never runs a program of it.

use std::path::Path;
use std::process::Command;

/// Subcommands that look at the work tree's state, submodules included: a submodule's or an
/// agent's nested repo's config (a clean filter, an fsmonitor) would run in the owner's process.
const LOOKS: [&str; 4] = ["status", "diff", "diff-index", "diff-files"];

/// ARGS with `--ignore-submodules=dirty` after a `LOOKS` subcommand: the `.gitmodules` of an
/// agent's checkout may say `ignore = none`, which beats `diff.ignoreSubmodules`, never a flag.
/// `dirty`, not `all`: a moved submodule commit still shows (the owner reviews the bump), 0 look
/// into a submodule's files (0 filter of it runs).
pub(crate) fn skip_submodules<'arg>(args: &[&'arg str]) -> Vec<&'arg str> {
    let mut args = args.to_vec();
    let mut sub = 0;

    // the subcommand: after git's own options (`-c name=value` and `-C dir` take 2 words)
    while args.get(sub).is_some_and(|arg| arg.starts_with('-')) {
        sub += if matches!(args[sub], "-c" | "-C") { 2 } else { 1 };
    }

    if let Some(at) = Some(sub).filter(|&at| args.get(at).is_some_and(|name| LOOKS.contains(name)))
        && !args.iter().any(|arg| arg.starts_with("--ignore-submodules"))
    {
        args.insert(at + 1, "--ignore-submodules=dirty");
    }

    args
}

/// `git -C DIR ARGS`: its stdout. None: it failed or did not start.
pub(crate) fn stdout(dir: &Path, args: &[&str]) -> Option<String> {
    run(dir, args, None, None).ok()
}

/// The `origin` URL of the checkout that holds DIR, read from its git config: 0 git call (a new
/// thread's 1st frame waits on it). None: 0 checkout or 0 origin. shortcut: `url.insteadOf` and
/// `include` are not followed; `git remote get-url` follows them.
pub(crate) fn origin_url(dir: &Path) -> Option<String> {
    let (_, common, _) = crate::infra::watch::git_dirs(dir)?;
    let config = std::fs::read_to_string(common.join("config")).ok()?;
    let mut in_origin = false;

    for line in config.lines().map(str::trim) {
        if line.starts_with('[') {
            in_origin = line.replace(' ', "") == "[remote\"origin\"]";
            continue;
        }

        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if in_origin && key.trim().eq_ignore_ascii_case("url") {
            return Some(value.trim().trim_matches('"').to_string());
        }
    }

    None
}

/// A local git call's deadline (a hung hook or credential helper never holds codehead).
pub(crate) const GIT_MAX: std::time::Duration = std::time::Duration::from_mins(10);

/// `git -C DIR ARGS` with INDEX as its index file and INPUT on stdin: its stdout. Err: why it
/// failed (`process::Finished::text`).
pub(crate) fn run(dir: &Path, args: &[&str], index: Option<&Path>, input: Option<&[u8]>) -> Result<String, String> {
    let env: Vec<(&str, &std::ffi::OsStr)> = index
        .map(|index| ("GIT_INDEX_FILE", index.as_os_str()))
        .into_iter()
        .collect();

    finished(dir, args, &env, input, GIT_MAX)?.text("git", GIT_MAX)
}

/// `git -C DIR ARGS` with ENV and INPUT on stdin, as it ended: 0 prompt, 0 look into
/// submodules, WAIT at most. Err: it did not start.
pub(crate) fn finished(
    dir: &Path,
    args: &[&str],
    env: &[(&str, &std::ffi::OsStr)],
    input: Option<&[u8]>,
    wait: std::time::Duration,
) -> Result<crate::infra::process::Finished, String> {
    let mut command = Command::new(crate::infra::pushlock::git_bin());

    command
        .arg("-C")
        .arg(dir)
        .args(skip_submodules(args))
        .env("GIT_TERMINAL_PROMPT", "0")
        .envs(env.iter().copied());

    crate::infra::process::run(command, input, wait).map_err(|error| format!("git: {error}"))
}

/// `stdout`, trimmed: 1 value (a hash, a branch, a path).
pub(crate) fn line(dir: &Path, args: &[&str]) -> Option<String> {
    stdout(dir, args).map(|text| text.trim().to_string())
}

/// git config of each git the host runs for an agent (its remote calls, its branch ops, a box
/// sync): the agent writes the worktree (hooks, a `.git` file that names another git dir), so 0
/// program of the repo runs outside the sandbox.
pub(crate) const AGENT_GUARDS: [(&str, &str); 4] = [
    ("core.hooksPath", "/dev/null"),
    ("core.fsmonitor", "false"),
    ("protocol.ext.allow", "never"),
    ("submodule.recurse", "false"),
];

/// `AGENT_GUARDS` as git's `-c key=value` arguments.
pub(crate) fn agent_guard_args() -> Vec<String> {
    AGENT_GUARDS
        .iter()
        .flat_map(|(key, value)| ["-c".to_string(), format!("{key}={value}")])
        .collect()
}

/// git config every git of codehead's processes gets (`guard_process`): 0 fsmonitor program,
/// 0 look into submodules or nested repos (their config is the agent's), 0 `ext::` transport.
const PROCESS_GUARDS: [(&str, &str); 5] = [
    ("core.fsmonitor", "false"),
    ("diff.ignoreSubmodules", "dirty"),
    // `GIT_GRAFT_FILE` below: git prints advice on it, in red in a hosted editor
    ("advice.graftFileDeprecated", "false"),
    ("submodule.recurse", "false"),
    ("protocol.ext.allow", "never"),
];

static OWNER_PARAMETERS: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

/// $`GIT_CONFIG_PARAMETERS` with `PROCESS_GUARDS` after the owner's own (the last one wins).
/// Call it first in `main`, while 1 thread runs.
pub(crate) fn guard_process() {
    let own = std::env::var("GIT_CONFIG_PARAMETERS")
        .ok()
        .filter(|text| !text.is_empty());
    let all = guarded(own.as_deref());

    OWNER_PARAMETERS.get_or_init(|| own);

    // SAFETY: `main` calls this before it starts any thread: 0 other reader of the env. 0
    // replace refs or grafts either: an agent's `git replace` or `info/grafts` would swap what
    // codehead reads of a commit (its parents: the merge-base, what counts as landed)
    unsafe {
        std::env::set_var("GIT_CONFIG_PARAMETERS", all);
        std::env::set_var("GIT_NO_REPLACE_OBJECTS", "1");
        std::env::set_var("GIT_GRAFT_FILE", "/dev/null");
    }
}

/// OWN parameters (`GIT_CONFIG_PARAMETERS`) with `PROCESS_GUARDS` after them.
pub(crate) fn guarded(own: Option<&str>) -> String {
    with_guards(own, &PROCESS_GUARDS)
}

/// OWN parameters (`GIT_CONFIG_PARAMETERS`) with GUARDS after them (the last one wins).
pub(crate) fn with_guards(own: Option<&str>, guards: &[(&str, &str)]) -> String {
    let guards: Vec<String> = guards.iter().map(|(key, value)| format!("'{key}={value}'")).collect();

    format!("{} {}", own.unwrap_or_default(), guards.join(" "))
        .trim()
        .to_string()
}

/// The owner's $`GIT_CONFIG_PARAMETERS` from before `guard_process`: an agent's harness gets
/// it back (its git works on its own repo as it would without codehead).
pub(crate) fn owner_parameters() -> Option<String> {
    OWNER_PARAMETERS.get().cloned().flatten()
}

#[cfg(test)]
#[path = "git_tests.rs"]
mod tests;
