//! `sandbox = "provider:<name>"`: a user script `~/.config/codehead/providers/<name>` starts,
//! pauses and deletes the box of a thread (the contract of Amp's self-hosted orbs). codehead
//! sets `OP` (`spawn`, `pause`, `delete`, `snapshot`), `THREAD_ID`, `IMAGE`, `SNAPSHOT`; on
//! `spawn` the script prints the box's SSH target (`user@host`, `user@host:port`) as its last
//! stdout line. codehead holds 0 provider account: the script and its CLI do.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::infra::ssh::Target;

/// A provider's box boots, installs codehead, starts sshd: max. this long.
const SPAWN_MAX: Duration = Duration::from_mins(10);
/// `pause`, `delete`, `snapshot`: max. this long.
const OTHER_MAX: Duration = Duration::from_mins(5);

/// 1 job for a provider script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Op {
    Spawn,
    Pause,
    Delete,
    /// After the setup ran on the box: keep the box's state as SNAPSHOT (a script without
    /// snapshots exits 0 and prints nothing).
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

/// Runs OP of provider NAME for JOB: its stdout. Err: 0 script, its exit code and stderr, or
/// a timeout.
pub(crate) fn run(name: &str, op: Op, job: &Job) -> Result<String, String> {
    let path = script(name)?;
    let max = if op == Op::Spawn { SPAWN_MAX } else { OTHER_MAX };
    let mut child = Command::new(&path)
        .envs(env(op, job))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("{}: {error}", path.display()))?;

    // read while it runs: a full pipe never stalls the script
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let started = Instant::now();

    let status = loop {
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
            break status;
        }

        if started.elapsed() > max {
            let _ = child.kill();

            return Err(format!(
                "provider {name} {}: no end after {} s",
                op.name(),
                max.as_secs()
            ));
        }

        std::thread::sleep(Duration::from_millis(200));
    };

    let stdout = stdout.join().unwrap_or_default();
    let stderr = stderr.join().unwrap_or_default();

    if status.success() {
        Ok(stdout)
    } else {
        Err(format!("provider {name} {} ({status}): {}", op.name(), stderr.trim()))
    }
}

/// PIPE read to its end on a thread.
fn drain(pipe: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut text = String::new();

        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_string(&mut text);
        }

        text
    })
}

/// The SSH target of a `spawn`'s OUTPUT: its last non-empty line, `user@host[:port]` or
/// `{"target": "user@host[:port]", "options": ["ProxyCommand=…"]}` (a box behind a gateway).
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
