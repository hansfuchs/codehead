//! SSH to the box of a remote thread (`sandbox = "ssh:<host>"`, `provider:<name>`): 1 command
//! on the box, the socket forward, git's transport. The owner's own SSH config and agent hold
//! the keys: codehead never reads `~/.ssh`. `BatchMode`: 0 password prompt in a detached relay.

use std::path::Path;
use std::process::Command;

/// Options of every ssh call: 0 prompt, a dead link noticed within 60 s.
const OPTIONS: [&str; 8] = [
    "-o",
    "BatchMode=yes",
    "-o",
    "ConnectTimeout=15",
    "-o",
    "ServerAliveInterval=15",
    "-o",
    "ServerAliveCountMax=4",
];

/// An SSH target: `user@host` (or an alias of `~/.ssh/config`), its port when not 22.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Target {
    pub host: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// More `-o` options (a provider's `ProxyCommand`): only from the owner's own provider
    /// script, never from a setting an agent writes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
}

impl Target {
    /// TEXT (`user@host`, `user@host:2222`) as a target. Err: an option, a shell character.
    pub(crate) fn parse(text: &str) -> Result<Target, String> {
        let text = text.trim();

        let (host, port) = match text.rsplit_once(':') {
            Some((host, port)) if port.chars().all(|digit| digit.is_ascii_digit()) && !port.is_empty() => (
                host,
                Some(port.parse::<u16>().map_err(|error| format!("port {port}: {error}"))?),
            ),
            _ => (text, None),
        };
        if !crate::infra::sandbox::valid_host(host) {
            return Err(format!("not an SSH target: {text:?}"));
        }

        Ok(Target {
            host: host.to_string(),
            port,
            options: Vec::new(),
        })
    }

    /// The target as `ssh` options: the port, the options, `--`, the host.
    pub(crate) fn args(&self) -> Vec<String> {
        let mut args: Vec<String> = OPTIONS.iter().map(|option| (*option).to_string()).collect();

        if let Some(port) = self.port {
            args.extend(["-p".into(), port.to_string()]);
        }

        for option in &self.options {
            args.extend(["-o".into(), option.clone()]);
        }

        args.push(self.host.clone());
        args
    }

    /// git's URL of PATH on the box.
    pub(crate) fn git_url(&self, path: &str) -> String {
        match self.port {
            Some(port) => format!("ssh://{}:{port}{path}", self.host),
            None => format!("{}:{path}", self.host),
        }
    }

    /// The text the owner reads (`box`, `box:2222`).
    pub(crate) fn label(&self) -> String {
        match self.port {
            Some(port) => format!("{}:{port}", self.host),
            None => self.host.clone(),
        }
    }
}

/// ARG for a POSIX shell: single quotes, a quote inside as `'\''`.
pub(crate) fn quote(arg: &str) -> String {
    if !arg.is_empty()
        && arg
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "-_./=:@,+".contains(character))
    {
        return arg.to_string();
    }

    format!("'{}'", arg.replace('\'', r"'\''"))
}

/// The box's shell line of `codehead ARGS`: codehead from the usual install dirs first (a
/// non-login shell over ssh has a short PATH).
pub(crate) fn codehead_line(args: &[&str]) -> String {
    let quoted: Vec<String> = args.iter().map(|arg| quote(arg)).collect();

    format!(
        "PATH=\"$HOME/.local/bin:$HOME/.cargo/bin:/usr/local/bin:$PATH\" exec codehead {}",
        quoted.join(" ")
    )
}

/// The ssh command of `codehead ARGS` on TARGET.
pub(crate) fn codehead(target: &Target, args: &[&str]) -> Command {
    let mut command = Command::new("ssh");

    command.arg("-T").args(target.args()).arg(codehead_line(args));
    command
}

/// A `codehead` call on a box: its deadline.
const RUN_MAX: std::time::Duration = std::time::Duration::from_mins(10);

/// `codehead ARGS` on TARGET with INPUT on its stdin: its stdout. Err: why it failed.
pub(crate) fn run(target: &Target, args: &[&str], input: &str) -> Result<String, String> {
    // a stalled box never holds the caller for good
    crate::infra::process::run(codehead(target, args), Some(input.as_bytes()), RUN_MAX)
        .map_err(|error| format!("ssh: {error}"))?
        .text(&format!("ssh {}", target.label()), RUN_MAX)
}

/// The forward of a remote thread: the box's host socket at LOCAL here, this machine's
/// upstream socket (`engine::remote::upstream`) at `remote_up` on the box. 0 shell on the box.
pub(crate) fn forward(target: &Target, local: &Path, remote: &str, local_up: &Path, remote_up: &str) -> Command {
    let mut command = Command::new("ssh");

    command
        .args([
            "-N",
            "-T",
            "-o",
            "ExitOnForwardFailure=yes",
            "-o",
            "StreamLocalBindUnlink=yes",
        ])
        .arg("-L")
        .arg(format!("{}:{remote}", local.display()))
        .arg("-R")
        .arg(format!("{remote_up}:{}", local_up.display()))
        .args(target.args());
    command
}

/// git's ssh command to TARGET: the same 0-prompt options, the target's own.
pub(crate) fn git_ssh_command(target: Option<&Target>) -> String {
    let mut parts = vec!["ssh".to_string()];

    parts.extend(OPTIONS.iter().map(|option| (*option).to_string()));

    for option in target.map_or(&[][..], |target| target.options.as_slice()) {
        parts.extend(["-o".to_string(), quote(option)]);
    }

    parts.join(" ")
}

/// The host ssh reaches for ALIAS (a `Host` of `~/.ssh/config`), as `ssh -G` resolves it. None: an
/// option, ssh failed.
pub(crate) fn hostname(alias: &str) -> Option<String> {
    if alias.is_empty() || alias.starts_with('-') {
        return None;
    }

    let output = Command::new("ssh")
        .args(["-G", alias])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;

    output
        .status
        .success()
        .then(|| config_hostname(&String::from_utf8_lossy(&output.stdout)))
        .flatten()
}

/// The `hostname` line of `ssh -G` output TEXT.
pub(crate) fn config_hostname(text: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.strip_prefix("hostname "))
        .map(|host| host.trim().to_lowercase())
        .filter(|host| !host.is_empty())
}

#[cfg(test)]
#[path = "ssh_tests.rs"]
mod tests;
