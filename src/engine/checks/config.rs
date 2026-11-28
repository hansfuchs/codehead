//! `.codehead/checks.toml`: the commands the lead confirmed, 1 per kind. An empty command = the
//! kind has 0 check in this repo (confirmed, never asked again).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::Kind;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Config {
    #[serde(default)]
    pub test: String,
    #[serde(default)]
    pub lint: String,
    #[serde(default)]
    pub types: String,
    #[serde(default)]
    pub format: String,
    /// Minutes 1 command may run; then it is killed and counts as failed.
    #[serde(default = "default_timeout")]
    pub timeout: u64,
}

fn default_timeout() -> u64 {
    30
}

impl Default for Config {
    fn default() -> Self {
        Self {
            test: String::new(),
            lint: String::new(),
            types: String::new(),
            format: String::new(),
            timeout: default_timeout(),
        }
    }
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    checks: Config,
}

impl Config {
    pub(crate) fn command(&self, kind: Kind) -> &str {
        match kind {
            Kind::Test => &self.test,
            Kind::Lint => &self.lint,
            Kind::Types => &self.types,
            Kind::Format => &self.format,
            Kind::Secrets | Kind::Deps => "",
        }
    }

    pub(crate) fn set(&mut self, kind: Kind, command: &str) {
        let slot = match kind {
            Kind::Test => &mut self.test,
            Kind::Lint => &mut self.lint,
            Kind::Types => &mut self.types,
            Kind::Format => &mut self.format,
            Kind::Secrets | Kind::Deps => return,
        };

        *slot = command.trim().to_string();
    }

    /// The kinds with a command, in ledger order.
    pub(crate) fn commands(&self) -> Vec<(Kind, String)> {
        Kind::COMMANDS
            .into_iter()
            .map(|kind| (kind, self.command(kind).to_string()))
            .filter(|(_, command)| !command.is_empty())
            .collect()
    }
}

pub(crate) fn path(dir: &Path) -> PathBuf {
    dir.join(".codehead").join("checks.toml")
}

/// DIR's confirmed checks. None: 0 file (never confirmed). Err: the file does not parse.
pub(crate) fn load(dir: &Path) -> Option<Result<Config, String>> {
    let text = crate::infra::agent_files::read_text(dir, ".codehead/checks.toml")?;

    Some(
        toml::from_str::<File>(&text)
            .map(|file| file.checks)
            .map_err(|error| format!("{}: {error}", path(dir).display())),
    )
}

/// CONFIG into DIR's `checks.toml` (the folder made if missing).
pub(crate) fn save(dir: &Path, config: &Config) -> Result<(), String> {
    let mut text = String::from(
        "# codehead runs these after each agent turn that changes files, and on the base.\n\
         # Exit code 0 = pass. Empty = this repo has 0 such check. Ship stays blocked on a red one.\n\
         [checks]\n",
    );

    for kind in Kind::COMMANDS {
        let _ = writeln!(text, "{} = {}", kind.key(), quoted(config.command(kind)));
    }

    let _ = writeln!(text, "timeout = {} # minutes per command", config.timeout);

    crate::engine::write_atomic(&path(dir), text.as_bytes()).map_err(|error| format!("checks.toml: {error}"))
}

fn quoted(command: &str) -> String {
    toml::Value::String(command.to_string()).to_string()
}

#[cfg(test)]
#[path = "checks_config_tests.rs"]
mod tests;
