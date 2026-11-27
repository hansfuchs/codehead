//! The host runs the git and gh calls of its sandboxed agents that need the owner's keys
//! (`infra::shim_forward`): outside the sandbox, after checks. The cwd: a checkout of the
//! thread. git: push / fetch / pull / ls-remote only to a configured remote, 0 options that
//! run a program, 0 hooks (the agent writes the worktree's hook files); config / remote: reads
//! and safe keys at once, the rest after the owner's yes (`engine::repo_config`). gh: the
//! commands of `shim_forward::GH`, `gh api` only to read.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

/// git options that name a program to run, or a git dir to use.
const GIT_REFUSED: [&str; 6] = [
    "--upload-pack",
    "--receive-pack",
    "--exec",
    "--git-dir",
    "--work-tree",
    "-c",
];

/// git subcommands that reach a remote.
const REMOTE_CALLS: [&str; 4] = ["push", "fetch", "pull", "ls-remote"];

/// gh api options that write (POST and more).
const GH_API_REFUSED: [&str; 7] = ["-f", "-F", "--field", "--raw-field", "--input", "-X", "--method"];

use super::repo_config::Gate;

/// The reply to REQUEST (`op: remote`) of a sandboxed agent of thread THREAD. ASK: the owner's
/// answer to a call that waits for it (the call, why); it blocks until then.
pub(crate) fn run(thread: &str, request: &Value, ask: &dyn Fn(&Call, &str) -> bool) -> Value {
    let result = checked(thread, request).and_then(|call| {
        if let Gate::Ask(why) = &call.gate
            && !ask(&call, why)
        {
            return Err(format!("the owner said no: {}", call.command_line()));
        }

        // on a remote thread's box: the owner's keys are on the relay's machine
        if crate::engine::remote::on_box()
            && let Some(reply) = crate::engine::remote::forward_call(thread, &call)
        {
            return Ok(reply);
        }

        call.run()
    });

    match result {
        Ok(reply) => reply,
        Err(error) => json!({"ok": false, "error": error}),
    }
}

/// 1 checked call.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Call {
    pub tool: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub agent: String,
    pub gate: Gate,
}

fn checked(thread: &str, request: &Value) -> Result<Call, String> {
    let stored = super::store::load(thread).ok_or_else(|| format!("thread {thread} gone"))?;
    let checkouts: Vec<PathBuf> = stored
        .all_checkouts()
        .into_iter()
        .map(|checkout| PathBuf::from(checkout.dir))
        .collect();

    check(request, &checkouts, &remotes)
}

/// REQUEST as a call: Err(why) when it leaves CHECKOUTS or does more than reach a remote.
/// REMOTES: the configured remotes of a dir.
pub(crate) fn check(
    request: &Value,
    checkouts: &[PathBuf],
    remotes: &dyn Fn(&Path) -> Vec<String>,
) -> Result<Call, String> {
    let text = |key: &str| request[key].as_str().unwrap_or_default().to_string();
    let args: Vec<String> = request["args"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|arg| arg.as_str().map(String::from))
        .collect();
    let cwd = Path::new(&text("cwd"))
        .canonicalize()
        .map_err(|error| format!("cwd: {error}"))?;

    let inside = checkouts
        .iter()
        .filter_map(|dir| dir.canonicalize().ok())
        .any(|dir| cwd.starts_with(dir));

    if !inside {
        return Err(format!("{}: not a checkout of this thread", cwd.display()));
    }

    let tool = text("tool");

    let gate = match (tool.as_str(), args.first().map(String::as_str)) {
        ("git", Some("config" | "remote")) => super::repo_config::gate(&args)?,
        ("git", _) => check_git(&args, &remotes(&cwd)).map(|()| Gate::Run)?,
        ("gh", _) => check_gh(&args).map(|()| Gate::Run)?,
        (other, _) => return Err(format!("{other}: not run by the host")),
    };

    Ok(Call {
        tool,
        args,
        cwd,
        agent: text("agent"),
        gate,
    })
}

/// ARGS of git: a remote subcommand first, 0 refused option, a remote of REMOTES (if named).
pub(crate) fn check_git(args: &[String], remotes: &[String]) -> Result<(), String> {
    let Some((sub, rest)) = args.split_first() else {
        return Err("git: 0 subcommand".into());
    };

    if !REMOTE_CALLS.contains(&sub.as_str()) {
        return Err(format!(
            "git {sub}: not run by the host (options before the subcommand neither)"
        ));
    }

    let refused = |arg: &String| {
        GIT_REFUSED
            .iter()
            .any(|flag| arg == flag || arg.starts_with(&format!("{flag}=")))
            || (sub == "ls-remote" && arg == "-u")
    };

    if let Some(arg) = rest.iter().find(|arg| refused(arg)) {
        return Err(format!("git {sub} {arg}: not run by the host"));
    }

    match rest.iter().find(|arg| !arg.starts_with('-')) {
        Some(remote) if !remotes.contains(remote) => Err(format!(
            "git {sub} {remote}: only a configured remote ({})",
            remotes.join(", ")
        )),
        _ => Ok(()),
    }
}

/// ARGS of gh: a command of `shim_forward::GH`; `gh api` only reads.
pub(crate) fn check_gh(args: &[String]) -> Result<(), String> {
    let sub = args.first().map_or_default(String::as_str);

    if !crate::infra::shim_forward::GH.contains(&sub) {
        return Err(format!("gh {sub}: not run by the host"));
    }

    let writes = |arg: &String| {
        GH_API_REFUSED.iter().any(|flag| {
            arg == flag || arg.starts_with(&format!("{flag}=")) || (flag.len() == 2 && arg.starts_with(flag))
        })
    };

    if sub == "api"
        && let Some(arg) = args.iter().find(|arg| writes(arg))
    {
        return Err(format!("gh api {arg}: the host runs gh api only to read"));
    }

    Ok(())
}

/// The remotes of the repo at DIR.
fn remotes(dir: &Path) -> Vec<String> {
    let Some(git) = crate::infra::pushlock::real_git() else {
        return Vec::new();
    };

    Command::new(git)
        .current_dir(dir)
        .arg("remote")
        .stderr(Stdio::null())
        .output()
        .map_or_default(|out| String::from_utf8_lossy(&out.stdout).lines().map(String::from).collect())
}

impl Call {
    /// The call as the owner reads it in an ask.
    pub(crate) fn command_line(&self) -> String {
        format!("{} {}", self.tool, self.args.join(" "))
    }

    fn run(&self) -> Result<Value, String> {
        let bin = crate::infra::pushlock::real_bin(&self.tool).ok_or_else(|| format!("0 {} on PATH", self.tool))?;
        let mut command = Command::new(bin);

        command
            .current_dir(&self.cwd)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GH_PROMPT_DISABLED", "1")
            .stdin(Stdio::null());

        if self.tool == "git" {
            // the agent writes the worktree's hook files: 0 hook runs outside the sandbox
            command.args(["-c", "core.hooksPath=/dev/null", "-c", "protocol.ext.allow=never"]);
        }

        // 1 push per checkout at a time, as the shim outside the sandbox does
        let lock = if self.args.first().is_some_and(|sub| sub == "push") && self.tool == "git" {
            self.push_lock()?
        } else {
            None
        };

        let out = command.args(&self.args).output().map_err(|error| error.to_string())?;

        drop(lock);

        Ok(json!({
            "ok": true,
            "code": out.status.code().unwrap_or(1),
            "stdout": String::from_utf8_lossy(&out.stdout),
            "stderr": String::from_utf8_lossy(&out.stderr),
        }))
    }

    fn push_lock(&self) -> Result<Option<crate::infra::pushlock::Guard>, String> {
        let Some(dir) = crate::infra::pushlock::git_dir(&self.cwd, &[]) else {
            return Ok(None);
        };

        let by = if self.agent.is_empty() { "agent" } else { &self.agent };

        crate::infra::pushlock::acquire_in(&dir, by, std::process::id())
            .map(Some)
            .map_err(|holder| format!("{}. The push did not run.", crate::infra::pushlock::busy_text(&holder)))
    }
}

#[cfg(test)]
#[path = "remote_calls_tests.rs"]
mod tests;
