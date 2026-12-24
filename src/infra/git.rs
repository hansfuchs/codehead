//! git reads of codehead with the real git, and the guards that keep it from running a program of an agent's checkout.

use std::path::Path;
use std::process::Command;

/// Subcommands that look into submodules: a nested repo's config (filter, fsmonitor) would run in the owner's process.
const LOOKS: [&str; 4] = ["status", "diff", "diff-index", "diff-files"];

/// Adds `--ignore-submodules=dirty` after `LOOKS`: beats `.gitmodules`, a moved submodule commit still shows.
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

/// Options of every diff codehead parses: the owner's config (colors, prefixes, diff tools) never changes its form.
pub(crate) const OWN_DIFF: [&str; 5] = [
    "--no-color",
    "--no-ext-diff",
    "--no-textconv",
    "--src-prefix=a/",
    "--dst-prefix=b/",
];

/// The path a diff header names (the text after `+++ `, `--- `, `rename to `). None: `/dev/null`.
pub(crate) fn header_path(text: &str) -> Option<String> {
    // git ends a name with a space in it with a tab
    let text = text.strip_suffix('\t').unwrap_or(text);
    if text == "/dev/null" {
        return None;
    }

    let name = match text.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')) {
        Some(quoted) => unquote(quoted),
        None => text.to_string(),
    };

    Some(match name.strip_prefix("a/").or_else(|| name.strip_prefix("b/")) {
        Some(path) => path.to_string(),
        None => name,
    })
}

/// A name git C-quoted (control characters, `"`, `\`, bytes as octal), without its quotes.
pub(crate) fn unquote(quoted: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = quoted.as_bytes();

    while let Some((&first, after)) = rest.split_first() {
        rest = after;

        if first != b'\\' {
            bytes.push(first);
            continue;
        }

        let octal = rest
            .get(..3)
            .filter(|digits| digits.iter().all(|digit| (b'0'..b'8').contains(digit)));

        if let Some(digits) = octal {
            let value = digits
                .iter()
                .fold(0u32, |value, digit| value * 8 + u32::from(digit - b'0'));

            bytes.push(value as u8);
            rest = &rest[3..];
            continue;
        }

        let Some((&escaped, after)) = rest.split_first() else {
            break;
        };

        bytes.push(match escaped {
            b'a' => 7,
            b'b' => 8,
            b't' => b'\t',
            b'n' => b'\n',
            b'v' => 11,
            b'f' => 12,
            b'r' => b'\r',
            other => other,
        });
        rest = after;
    }

    String::from_utf8_lossy(&bytes).into_owned()
}

/// `git -C DIR ARGS`: its stdout. None: it failed or did not start.
pub(crate) fn stdout(dir: &Path, args: &[&str]) -> Option<String> {
    run(dir, args, None, None).ok()
}

/// The `origin` URL, 0 git call. shortcut: skips `url.insteadOf` and `include`, use `git remote get-url` for them.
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

/// `git -C DIR ARGS` with INDEX as its index file and INPUT on stdin: its stdout. Err: why it failed.
pub(crate) fn run(dir: &Path, args: &[&str], index: Option<&Path>, input: Option<&[u8]>) -> Result<String, String> {
    let env: Vec<(&str, &std::ffi::OsStr)> = index
        .map(|index| ("GIT_INDEX_FILE", index.as_os_str()))
        .into_iter()
        .collect();

    finished(dir, args, &env, input, GIT_MAX)?.text("git", GIT_MAX)
}

/// `git -C DIR ARGS` as it ended: 0 prompt, 0 look into submodules, WAIT at most. Err: it did not start.
pub(crate) fn finished(
    dir: &Path,
    args: &[&str],
    env: &[(&str, &std::ffi::OsStr)],
    input: Option<&[u8]>,
    wait: std::time::Duration,
) -> Result<crate::infra::process::Finished, String> {
    crate::infra::unguarded::check(dir)?;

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

/// git config of each git the host runs for an agent: 0 program of the agent's repo runs outside the sandbox.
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

/// git config of every git codehead runs: 0 fsmonitor, 0 look into nested repos (the agent's config), 0 `ext::`.
const PROCESS_GUARDS: [(&str, &str); 5] = [
    ("core.fsmonitor", "false"),
    ("diff.ignoreSubmodules", "dirty"),
    // `GIT_GRAFT_FILE` below: git prints advice on it, in red in a hosted editor
    ("advice.graftFileDeprecated", "false"),
    ("submodule.recurse", "false"),
    ("protocol.ext.allow", "never"),
];

static OWNER_PARAMETERS: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

/// Appends `PROCESS_GUARDS` to the owner's $`GIT_CONFIG_PARAMETERS` (the last wins). Call it while 1 thread runs.
pub(crate) fn guard_process() {
    let own = std::env::var("GIT_CONFIG_PARAMETERS")
        .ok()
        .filter(|text| !text.is_empty());
    let all = guarded(own.as_deref());

    OWNER_PARAMETERS.get_or_init(|| own);

    // SAFETY: `main` calls this before it starts any thread: 0 other reader of the env
    unsafe {
        std::env::set_var("GIT_CONFIG_PARAMETERS", all);

        // an agent's `git replace` or grafts would swap what codehead reads of a commit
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

/// The owner's $`GIT_CONFIG_PARAMETERS` from before `guard_process`: an agent's harness gets it back.
pub(crate) fn owner_parameters() -> Option<String> {
    OWNER_PARAMETERS.get().cloned().flatten()
}

#[cfg(test)]
#[path = "git_tests.rs"]
mod tests;
