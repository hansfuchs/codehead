//! `sandbox = "provider:<name>"`: a user script starts, pauses and deletes a thread's box, codehead holds 0 account.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::infra::ssh::Target;

/// A provider's box boots, installs codehead, starts sshd: max. this long.
pub(crate) const SPAWN_MAX: Duration = Duration::from_mins(10);
/// `pause`, `delete`, `snapshot`: max. this long.
const OTHER_MAX: Duration = Duration::from_mins(5);

/// 1 job for a provider script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Op {
    Spawn,
    Pause,
    Delete,
    /// Keep the box's state as SNAPSHOT after the setup; a script without snapshots exits 0 and prints nothing.
    Snapshot,
}

impl Op {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Op::Spawn => "spawn",
            Op::Pause => "pause",
            Op::Delete => "delete",
            Op::Snapshot => "snapshot",
        }
    }
}

/// What a script gets besides OP.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Job {
    pub thread: String,
    /// The image to boot (`container_image`, or the repo's devcontainer image).
    pub image: String,
    /// The setup snapshot to boot from (`spawn`), or to make (`snapshot`). Empty: none.
    pub snapshot: String,
}

/// The providers dir: `~/.config/codehead/providers`.
pub(crate) fn dir() -> PathBuf {
    crate::engine::config_dir().join("providers")
}

/// The script of provider NAME. Err: 0 such file, or not executable.
pub(crate) fn script(name: &str) -> Result<PathBuf, String> {
    use std::os::unix::fs::PermissionsExt;

    if !crate::infra::sandbox::valid_name(name) {
        return Err(format!("provider name {name:?}: letters, digits, - and _ only"));
    }

    let path = dir().join(name);
    let mode = std::fs::metadata(&path)
        .map_err(|_| format!("0 provider script {}", path.display()))?
        .permissions()
        .mode();
    if mode & 0o111 == 0 {
        return Err(format!("{} is not executable (chmod +x)", path.display()));
    }

    Ok(path)
}

/// The env of OP for JOB.
pub(crate) fn env(op: Op, job: &Job) -> Vec<(&'static str, String)> {
    vec![
        ("OP", op.name().to_string()),
        ("THREAD_ID", job.thread.clone()),
        ("IMAGE", job.image.clone()),
        ("SNAPSHOT", job.snapshot.clone()),
    ]
}

/// Runs OP of provider NAME for JOB: its stdout. Err: 0 script, its exit code and stderr, or a timeout.
pub(crate) fn run(name: &str, op: Op, job: &Job) -> Result<String, String> {
    run_script(&script(name)?, name, op, job)
}

fn run_script(path: &Path, name: &str, op: Op, job: &Job) -> Result<String, String> {
    let max = if op == Op::Spawn { SPAWN_MAX } else { OTHER_MAX };
    let mut command = Command::new(path);

    command.envs(env(op, job));

    let ended =
        crate::infra::process::run(command, None, max).map_err(|error| format!("{}: {error}", path.display()))?;
    if ended.timed_out {
        return Err(format!(
            "provider {name} {}: no end after {} s",
            op.name(),
            max.as_secs()
        ));
    }

    if ended.success() {
        return Ok(String::from_utf8_lossy(&ended.stdout).into_owned());
    }

    let code = ended
        .code
        .map_or_else(|| "killed".to_string(), |code| format!("exit code {code}"));

    Err(format!(
        "provider {name} {} ({code}): {}",
        op.name(),
        String::from_utf8_lossy(&ended.stderr).trim()
    ))
}

/// The SSH target in a `spawn`'s OUTPUT, its last non-empty line: `user@host[:port]` or JSON with `target`, `options`.
pub(crate) fn target_of(output: &str) -> Result<Target, String> {
    let line = output
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .ok_or("the provider's spawn printed 0 SSH target")?;
    let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
        return Target::parse(line);
    };

    let mut target = Target::parse(value["target"].as_str().unwrap_or_default())?;

    target.options = value["options"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|option| option.as_str())
        .filter(|option| !option.contains('\n'))
        .map(String::from)
        .collect();

    Ok(target)
}

/// Boots the box of JOB with provider NAME: its SSH target.
pub(crate) fn spawn(name: &str, job: &Job) -> Result<Target, String> {
    target_of(&run(name, Op::Spawn, job)?)
}

#[cfg(test)]
#[path = "providers_tests.rs"]
mod tests;
