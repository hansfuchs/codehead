//! `.codehead/tracker.toml`: which tracker, its team, status back, the state names.

use std::path::Path;

use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    Github,
    Gitlab,
    Linear,
}

impl Kind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Kind::Github => "GitHub",
            Kind::Gitlab => "GitLab",
            Kind::Linear => "Linear",
        }
    }
}

/// The tracker's name of each phase: Linear's workflow states, GitHub / GitLab labels. Empty: 0 label set.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct States {
    #[serde(default)]
    pub started: String,
    #[serde(default)]
    pub review: String,
    #[serde(default)]
    pub done: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct Config {
    pub kind: Kind,
    /// Linear: the team key (`ENG`). Empty: the issues assigned to the key's user.
    #[serde(default)]
    pub team: String,
    /// Status back on: start, PR, merge move the issue.
    #[serde(default = "on")]
    pub status: bool,
    /// The file's state names. None: the kind's defaults (`states()`).
    #[serde(default)]
    pub states: Option<States>,
}

fn on() -> bool {
    true
}

#[derive(Deserialize)]
struct File {
    tracker: Config,
}

impl Config {
    /// REPO's tracker config. None: 0 file, or it does not parse.
    pub(crate) fn load(repo: &Path) -> Option<Config> {
        let text = std::fs::read_to_string(super::config_path(repo)).ok()?;

        Config::parse(&text).ok()
    }

    pub(crate) fn parse(text: &str) -> Result<Config, String> {
        let file: File = toml::from_str(text).map_err(|error| format!("tracker.toml: {error}"))?;

        Ok(file.tracker)
    }

    /// The state names: the file's, else the kind's defaults.
    pub(crate) fn states(&self) -> States {
        self.states.clone().unwrap_or_else(|| States::of(self.kind))
    }
}

impl States {
    /// Linear: its default workflow names. GitHub, GitLab: 0 labels (assign + close only).
    pub(crate) fn of(kind: Kind) -> States {
        match kind {
            Kind::Linear => States {
                started: "In Progress".into(),
                review: "In Review".into(),
                done: "Done".into(),
            },
            Kind::Github | Kind::Gitlab => States {
                started: String::new(),
                review: String::new(),
                done: String::new(),
            },
        }
    }

    pub(crate) fn name(&self, phase: super::Phase) -> &str {
        match phase {
            super::Phase::Started => &self.started,
            super::Phase::Review => &self.review,
            super::Phase::Done => &self.done,
        }
    }

    /// The names of the phases before PHASE (their labels go off when PHASE comes: a phase can be left out).
    pub(crate) fn before(&self, phase: super::Phase) -> Vec<&str> {
        let names = match phase {
            super::Phase::Started => vec![],
            super::Phase::Review => vec![self.started.as_str()],
            super::Phase::Done => vec![self.started.as_str(), self.review.as_str()],
        };

        names
            .into_iter()
            .filter(|name| !name.is_empty() && *name != self.name(phase))
            .collect()
    }
}
