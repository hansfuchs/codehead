//! A sequence step's `check`: what codehead runs after the agent reports the step done. Its exit
//! code decides done; its failures go back to the agent.

use std::path::Path;
use std::time::Duration;

use super::{Config, Kind, run};

/// The outcome of a step's check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StepCheck {
    pub passed: bool,
    /// The command that failed (all passed: every command, ` && `-joined).
    pub command: String,
    /// The failures of its output (`ship::digest`), empty on a pass.
    pub digest: String,
}

/// The commands of CHECK in DIR: `checks` = every confirmed command; `tests` / `test`, `lint`,
/// `types`, `format` = that one of `checks.toml`; anything else: the command itself. Empty: 0
/// command (a kind the repo confirmed as none). Err: `checks.toml` is missing or broken.
pub(crate) fn step_commands(dir: &Path, check: &str) -> Result<Vec<String>, String> {
    let check = check.trim();

    let kind = match check {
        "tests" | "test" => Some(Kind::Test),
        "lint" => Some(Kind::Lint),
        "types" => Some(Kind::Types),
        "format" => Some(Kind::Format),
        _ => None,
    };
    if kind.is_none() && check != "checks" {
        return Ok(vec![check.to_string()]);
    }

    let config: Config = match super::config::load(dir) {
        Some(loaded) => loaded?,
        None => {
            return Err(
                "0 confirmed checks: confirm them first (`thread` op `checks`), then report the step again".into(),
            );
        }
    };

    Ok(match kind {
        Some(kind) => vec![config.command(kind).to_string()]
            .into_iter()
            .filter(|command| !command.is_empty())
            .collect(),
        None => config.commands().into_iter().map(|(_, command)| command).collect(),
    })
}

/// COMMANDS in DIR one after another, the 1st failure stops (TIMEOUT per command).
pub(crate) fn run_step(dir: &Path, commands: &[String], timeout: Duration) -> StepCheck {
    for command in commands {
        let output = match run::shell(dir, command, timeout) {
            Ok(output) => output,
            Err(error) => return failed(command, error),
        };
        if output.timed_out {
            return failed(command, format!("timeout after {} s", timeout.as_secs()));
        }

        if !output.passed() {
            return failed(command, crate::domain::ship::digest(&output.text));
        }
    }

    StepCheck {
        passed: true,
        command: commands.join(" && "),
        digest: String::new(),
    }
}

fn failed(command: &str, digest: String) -> StepCheck {
    StepCheck {
        passed: false,
        command: command.to_string(),
        digest,
    }
}

/// The timeout of DIR's checks (`checks.toml`, else the default).
pub(crate) fn timeout(dir: &Path) -> Duration {
    let minutes = match super::config::load(dir) {
        Some(Ok(config)) => config.timeout,
        _ => Config::default().timeout,
    };

    Duration::from_secs(minutes.max(1) * 60)
}

#[cfg(test)]
#[path = "checks_steps_tests.rs"]
mod tests;
