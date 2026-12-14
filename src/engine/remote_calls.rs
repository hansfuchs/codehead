//! The host runs the git and gh calls of its sandboxed agents that need the owner's keys
//! (`infra::shim_forward`): outside the sandbox, after checks. The cwd: a checkout of the
//! thread. git: push / fetch / pull / ls-remote only to a configured remote, 0 options that
//! run a program, 0 hooks (the agent writes the worktree's hook files); config / remote: reads
//! and safe keys at once, the rest after the owner's yes (`engine::repo_config`); the writes of
//! `shim_writes` after `engine::repo_writes`. gh: the commands of `shim_forward::GH`, `gh api`
//! only to read.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

/// A call's deadline: under the shim's 15 min wait for the reply.
const CALL_MAX: std::time::Duration = std::time::Duration::from_mins(14);

/// git subcommands that reach a remote.
const REMOTE_CALLS: [&str; 4] = ["push", "fetch", "pull", "ls-remote"];

use crate::domain::spaces::Space;
use crate::infra::git::{AGENT_GUARDS, agent_guard_args};
use crate::infra::shim_writes::WRITES;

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
    /// The thread's space: its owners, gh login, ssh key, git identity (`space_remotes`).
    pub space: Option<Space>,
}

fn checked(thread: &str, request: &Value) -> Result<Call, String> {
    let stored = super::store::load(thread).ok_or_else(|| format!("thread {thread} gone"))?;
    let checkouts: Vec<PathBuf> = stored
        .all_checkouts()
        .into_iter()
        .map(|checkout| PathBuf::from(checkout.dir))
        .collect();

    let space = crate::domain::spaces::find(stored.space.as_deref())?;

    check(request, &checkouts, &remotes, space.as_ref())
}

/// REQUEST as a call: Err(why) when it leaves CHECKOUTS or does more than reach a remote.
/// REMOTES: the configured remotes of a dir. SPACE: the thread's (`space_remotes`).
pub(crate) fn check(
    request: &Value,
    checkouts: &[PathBuf],
    remotes: &dyn Fn(&Path) -> Vec<String>,
    space: Option<&Space>,
) -> Result<Call, String> {
    let text = |key: &str| request[key].as_str().unwrap_or_default().to_string();
    let args: Vec<String> = request["args"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|arg| arg.as_str().map(String::from))
        .collect();
    let here = Path::new(&text("cwd"))
        .canonicalize()
        .map_err(|error| format!("cwd: {error}"))?;

    // the main checkout's lefthook remotes lie in its `.git`: they go first
    if crate::infra::shim_forward::in_lefthook_remotes(&here)
        && let Some(root) = super::lefthook_remotes::root_of(&here, checkouts)
    {
        return lefthook_call(request, &args, here, &root, checkouts, remotes, space);
    }

    // the call runs at the checkout's root, never in the agent's cwd: a nested repo there (its
    // own `.git`, its config naming programs) would be the repo git uses
    let Some(cwd) = checkouts
        .iter()
        .filter_map(|dir| dir.canonicalize().ok())
        .filter(|dir| here.starts_with(dir))
        .max_by_key(|dir| dir.components().count())
    else {
        return Err(format!("{}: not a checkout of this thread", here.display()));
    };

    let tool = text("tool");
    let (gate, args) = gate(&tool, args, &here, &cwd, remotes, space)?;

    Ok(Call {
        tool,
        args,
        cwd,
        agent: text("agent"),
        gate,
        space: space.cloned(),
    })
}

/// The gate of TOOL ARGS of an agent in HERE, run at the checkout ROOT, and the args it runs.
fn gate(
    tool: &str,
    args: Vec<String>,
    here: &Path,
    root: &Path,
    remotes: &dyn Fn(&Path) -> Vec<String>,
    space: Option<&Space>,
) -> Result<(Gate, Vec<String>), String> {
    let sub = args.first().map_or("", String::as_str);
    let default = |sub: &str| effective_remote(root, sub);

    let gate = match (tool, sub) {
        ("git", "config" | "remote") => super::repo_config::gate(&args)?,
        ("git", _) if WRITES.contains(&sub) => return super::repo_writes::gate(&args, here, root),
        ("git", _) => {
            check_git(&args, &remotes(root), &default)?;
            super::space_remotes::check_git(&args, root, space, &remotes(root), &default)?;
            Gate::Run
        }
        ("gh", _) => check_gh(&args, github_repo(root).as_deref(), space).map(|()| Gate::Run)?,
        (other, _) => return Err(format!("{other}: not run by the host")),
    };

    Ok((gate, args))
}

/// REQUEST (ARGS) in CWD, a lefthook remotes dir (ROOT) of the thread's CHECKOUTS
/// (`lefthook_remotes`): Err unless git clones, fetches or checks out a repo of their owners.
fn lefthook_call(
    request: &Value,
    args: &[String],
    cwd: PathBuf,
    root: &Path,
    checkouts: &[PathBuf],
    remotes: &dyn Fn(&Path) -> Vec<String>,
    space: Option<&Space>,
) -> Result<Call, String> {
    if request["tool"] != "git" {
        return Err(format!("{}: git only in a lefthook remotes dir", cwd.display()));
    }

    let owners: Vec<String> = checkouts
        .iter()
        .filter_map(|checkout| github_repo(checkout))
        .filter_map(|repo| repo.split_once('/').map(|(owner, _)| owner.to_string()))
        .collect();

    super::lefthook_remotes::check(args, &cwd, root, &owners, remotes)?;
    super::space_remotes::check_clone(args, &cwd, space)?;

    Ok(Call {
        tool: "git".into(),
        args: args.to_vec(),
        cwd,
        agent: request["agent"].as_str().unwrap_or_default().to_string(),
        gate: Gate::Run,
        space: space.cloned(),
    })
}

/// ARGS of git: a remote subcommand first, its options in full from an allowlist
/// (`remote_rules`), a remote of REMOTES: the one named, else the one git takes (DEFAULT of the
/// subcommand: `branch.<b>.pushRemote`, `branch.<b>.remote`, `origin`).
pub(crate) fn check_git(args: &[String], remotes: &[String], default: &dyn Fn(&str) -> String) -> Result<(), String> {
    let Some((sub, rest)) = args.split_first() else {
        return Err("git: 0 subcommand".into());
    };
    if !REMOTE_CALLS.contains(&sub.as_str()) {
        return Err(format!(
            "git {sub}: not run by the host (options before the subcommand neither)"
        ));
    }

    let remote = super::remote_rules::git_operand(sub, rest)?.unwrap_or_else(|| default(sub));
    if remotes.contains(&remote) {
        return Ok(());
    }

    Err(format!(
        "git {sub} {remote}: only a configured remote ({})",
        remotes.join(", ")
    ))
}

/// ARGS of gh: a command and action of `remote_rules`, 0 flag that reads a host file, sends
/// elsewhere or (gh api) writes.
pub(crate) fn check_gh(args: &[String], repo: Option<&str>, space: Option<&Space>) -> Result<(), String> {
    super::remote_rules::check_gh(args, repo, space)
}

/// The GitHub `owner/name` of DIR's `origin`. None: 0 such remote.
fn github_repo(dir: &Path) -> Option<String> {
    let url = crate::infra::git::line(dir, &["remote", "get-url", "origin"])?;

    super::remote_rules::github_repo(&url)
}

/// The remote git's SUB takes in DIR with 0 remote named.
fn effective_remote(dir: &Path, sub: &str) -> String {
    let config = |key: &str| crate::infra::git::line(dir, &["config", "--get", key]).filter(|value| !value.is_empty());

    let branch = crate::domain::threads::current_branch(dir);
    let mut keys = Vec::new();

    if sub == "push" {
        keys.push(format!("branch.{branch}.pushRemote"));
        keys.push("remote.pushDefault".to_string());
    }

    keys.push(format!("branch.{branch}.remote"));

    keys.iter()
        .find_map(|key| config(key))
        .unwrap_or_else(|| "origin".into())
}

/// The remotes of the repo at DIR.
fn remotes(dir: &Path) -> Vec<String> {
    crate::infra::git::stdout(dir, &["remote"]).map_or_default(|out| out.lines().map(String::from).collect())
}

impl Call {
    /// The call as the owner reads it in an ask.
    pub(crate) fn command_line(&self) -> String {
        format!("{} {}", self.tool, self.args.join(" "))
    }

    /// The call's reply. A repo write (`repo_writes`): a config change beyond its own keys undone,
    /// exit code 1.
    fn run(&self) -> Result<Value, String> {
        let writes = self.tool == "git" && self.args.first().is_some_and(|sub| WRITES.contains(&sub.as_str()));
        let snapshot = writes.then(|| super::repo_writes::Snapshot::take(&self.cwd));
        let mut reply = self.spawn()?;

        if let Some(Err(why)) = snapshot.map(|snapshot| snapshot.keep()) {
            let stderr = reply["stderr"].as_str().unwrap_or_default();

            reply["stderr"] = format!("{stderr}{why}\n").into();
            reply["code"] = 1.into();
        }

        Ok(reply)
    }

    fn spawn(&self) -> Result<Value, String> {
        let bin = crate::infra::pushlock::real_bin(&self.tool).ok_or_else(|| format!("0 {} on PATH", self.tool))?;
        let mut command = Command::new(bin);

        command
            .current_dir(&self.cwd)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GH_PROMPT_DISABLED", "1");

        // git, and the git calls gh makes: 0 program of the agent's repo runs here
        command
            .env(
                "GIT_CONFIG_PARAMETERS",
                crate::infra::git::with_guards(std::env::var("GIT_CONFIG_PARAMETERS").ok().as_deref(), &AGENT_GUARDS),
            )
            .env("GIT_EDITOR", "true")
            .env("GIT_SEQUENCE_EDITOR", "true");

        if self.tool == "git" {
            command.args(agent_guard_args());
        }

        self.space_env(&mut command)?;

        // 1 push per checkout at a time, as the shim outside the sandbox does
        let lock = if self.args.first().is_some_and(|sub| sub == "push") && self.tool == "git" {
            self.push_lock()?
        } else {
            None
        };

        command.args(&self.args);

        // a hung push never keeps the push lock (the shim waits 15 min for its reply)
        let out = crate::infra::process::run(command, None, CALL_MAX)?;

        drop(lock);

        let mut stderr = String::from_utf8_lossy(&out.stderr).into_owned();

        if out.timed_out {
            let _ = write!(stderr, "\ncodehead: stopped after {} min", CALL_MAX.as_secs() / 60);
        }

        Ok(json!({
            "ok": true,
            "code": out.code.unwrap_or(1),
            "stdout": String::from_utf8_lossy(&out.stdout),
            "stderr": stderr,
        }))
    }

    /// The space's gh login and ssh key on COMMAND. Built here, never kept in the call: its
    /// Debug and the ask never show the token.
    fn space_env(&self, command: &mut Command) -> Result<(), String> {
        let Some(space) = &self.space else {
            return Ok(());
        };

        let user = &space.github.user;
        let token = crate::infra::gh::token(user);

        // without its token gh would run as the owner's default login
        if self.tool == "gh" && !user.is_empty() && token.is_none() {
            return Err(format!(
                "gh refused: 0 token of gh login {user} of space {} (gh auth login)",
                space.name
            ));
        }

        let gh = crate::infra::pushlock::real_bin("gh").unwrap_or_else(|| "gh".into());
        let (env, git) = super::space_remotes::host_env(space, token.as_deref(), &gh);

        command.envs(env);
        crate::infra::sandbox::set_git_config(command, &git);

        Ok(())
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
