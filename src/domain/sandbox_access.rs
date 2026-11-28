//! The owner's sandbox access of a thread: a template for everything outside the thread's
//! checkouts, levels per path on top. 3 layers: the settings, the thread's repo (its default,
//! `<data>/sandbox-repos.json`), the thread's own. Only the owner sets them (the settings, the
//! access panel): 0 agent tool changes them, and the sandbox keeps codehead's own files (the
//! data dir too) read only. A repo's default never lives in the repo: its agents write there.
//! The policy built from it: `engine::sandbox_policy`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// What an agent may do in a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Level {
    Hidden,
    Read,
    Write,
}

impl Level {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Level::Hidden => "hidden",
            Level::Read => "read",
            Level::Write => "write",
        }
    }

    /// The level after a toggle: write → read → hidden → write.
    pub(crate) fn next(self) -> Level {
        match self {
            Level::Write => Level::Read,
            Level::Read => Level::Hidden,
            Level::Hidden => Level::Write,
        }
    }
}

/// What an agent gets outside its thread's checkouts (secrets: always hidden).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Template {
    /// Read + write everywhere.
    Open,
    /// Read everywhere, write in the thread's checkouts (the default: an agent that writes all
    /// of $HOME finds a way to run code as the owner in a path 0 list names).
    #[default]
    Read,
    /// Other repos and worktrees hidden, write in the thread's checkouts.
    Private,
}

impl Template {
    pub(crate) const ALL: [Template; 3] = [Template::Open, Template::Read, Template::Private];

    pub(crate) fn parse(text: &str) -> Option<Template> {
        match text.trim() {
            "open" => Some(Template::Open),
            "" | "read" => Some(Template::Read),
            "private" => Some(Template::Private),
            _ => None,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Template::Open => "open",
            Template::Read => "read",
            Template::Private => "private",
        }
    }

    pub(crate) fn help(self) -> &'static str {
        match self {
            Template::Open => "read + write everywhere · secrets hidden",
            Template::Read => "read everywhere · write in the thread's repos",
            Template::Private => "only the thread's repos · other repos hidden",
        }
    }

    /// The level of a path outside the thread's checkouts.
    pub(crate) fn level(self) -> Level {
        match self {
            Template::Open => Level::Write,
            Template::Read => Level::Read,
            Template::Private => Level::Hidden,
        }
    }
}

/// The level of 1 path (and everything below it).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Rule {
    pub path: PathBuf,
    pub level: Level,
}

/// A thread's own access, or the owner's defaults. TEMPLATE None: the defaults' template.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Access {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<Template>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<Rule>,
}

impl Access {
    pub(crate) fn is_empty(&self) -> bool {
        self.template.is_none() && self.rules.is_empty()
    }

    /// PATH's own rule; None: 0 rule of its own.
    pub(crate) fn rule(&self, path: &Path) -> Option<Level> {
        self.rules.iter().find(|rule| rule.path == path).map(|rule| rule.level)
    }

    /// PATH at LEVEL (its rule replaced); None: its rule goes.
    pub(crate) fn set(&mut self, path: &Path, level: Option<Level>) {
        self.rules.retain(|rule| rule.path != path);

        if let Some(level) = level {
            self.rules.push(Rule {
                path: path.to_path_buf(),
                level,
            });
        }
    }

    /// The template that applies (the default one when unset).
    pub(crate) fn template(&self) -> Template {
        self.template.unwrap_or_default()
    }

    /// The level of PATH: the rule of PATH or of its nearest parent, else the template's.
    pub(crate) fn level(&self, path: &Path) -> Level {
        self.rules
            .iter()
            .filter(|rule| path.starts_with(&rule.path))
            .max_by_key(|rule| rule.path.components().count())
            .map_or_else(|| self.template().level(), |rule| rule.level)
    }

    /// The chip text: the template, the count of rules.
    pub(crate) fn summary(&self) -> String {
        match self.rules.len() {
            0 => self.template().name().to_string(),
            1 => format!("{} · 1 path", self.template().name()),
            count => format!("{} · {count} paths", self.template().name()),
        }
    }
}

/// The owner's defaults: `sandbox_access`, then `sandbox_write`, `sandbox_read`, `sandbox_deny`.
pub(crate) fn defaults(settings: &crate::infra::config::Sandbox) -> Access {
    let mut access = Access {
        template: Some(Template::parse(&settings.access).unwrap_or_default()),
        rules: Vec::new(),
    };

    for (paths, level) in [
        (&settings.write, Level::Write),
        (&settings.read, Level::Read),
        (&settings.deny, Level::Hidden),
    ] {
        for path in paths {
            access.set(path, Some(level));
        }
    }

    access
}

/// What applies to a thread with access OWN: DEFAULTS, OWN on top (its template, its rule of
/// each path).
pub(crate) fn effective(defaults: &Access, own: &Access) -> Access {
    let mut access = defaults.clone();

    access.template = Some(own.template.or(defaults.template).unwrap_or_default());

    for rule in &own.rules {
        access.set(&rule.path, Some(rule.level));
    }

    access
}

/// The defaults of a thread in REPO: SETTINGS's, REPO's own default on top.
pub(crate) fn defaults_in(settings: &crate::infra::config::Sandbox, repo: Option<&Path>) -> Access {
    let base = defaults(settings);

    match repo {
        Some(repo) => effective(&base, &repo_default(repo)),
        None => base,
    }
}

/// The access of a thread in REPO with its own access OWN, under the settings now.
pub(crate) fn of_thread(own: &Access, repo: Option<&Path>) -> Access {
    effective(&defaults_in(&crate::infra::config::sandbox(), repo), own)
}

/// The access of thread record THREAD: its repo's default and its own on the settings.
pub(crate) fn of_record(thread: &crate::engine::store::Thread) -> Access {
    of_thread(
        &thread.access,
        crate::domain::threads::repo_of_thread_store(thread).as_deref(),
    )
}

fn repos_file() -> PathBuf {
    crate::engine::data_dir().join("sandbox-repos.json")
}

fn repo_defaults() -> std::collections::BTreeMap<PathBuf, Access> {
    std::fs::read_to_string(repos_file())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// REPO's own default (empty: the settings').
pub(crate) fn repo_default(repo: &Path) -> Access {
    repo_defaults().remove(repo).unwrap_or_default()
}

/// REPO's default: ACCESS (empty: 0 own default). Under the file's lock: 2 views at once lose
/// 0 repo.
pub(crate) fn set_repo_default(repo: &Path, access: &Access) -> Result<(), String> {
    let lock = repos_file().with_extension("lock");

    crate::engine::locked(&lock, || {
        let mut all = repo_defaults();

        if access.is_empty() {
            all.remove(repo);
        } else {
            all.insert(repo.to_path_buf(), access.clone());
        }

        let text = serde_json::to_string_pretty(&all).map_err(|error| error.to_string())?;

        crate::engine::write_atomic(&repos_file(), text.as_bytes()).map_err(|error| error.to_string())
    })
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
#[path = "sandbox_access_tests.rs"]
mod tests;
