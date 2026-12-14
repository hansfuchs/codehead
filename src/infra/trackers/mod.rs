//! Issue trackers: GitHub Issues (`gh`), GitLab issues (`glab`), Linear (GraphQL over `curl`,
//! personal API key). 1 trait, configured per repo in `.codehead/tracker.toml` (git-tracked):
//!
//! ```toml
//! [tracker]
//! kind = "linear"        # github | gitlab | linear
//! team = "ENG"           # linear: the team key (empty: the issues assigned to the key's user)
//! status = true          # status back: start → started, PR → review, merged → done
//!
//! [tracker.states]       # linear: workflow state names; github / gitlab: labels
//! started = "In Progress"
//! review = "In Review"
//! done = "Done"
//! ```
//!
//! The Linear key: `$LINEAR_API_KEY`, else the keychain (service `codehead`, account `linear`;
//! `codehead linear-key` stores it).
//! 0 webhook, 0 trigger: codehead polls when the owner opens a picker or a thread.

use std::path::{Path, PathBuf};

mod branch_prs;
mod config;
mod github;
mod gitlab;
mod images;
mod linear;
mod run;

pub(crate) use branch_prs::{BranchPr, of_branch as branch_prs};
pub(crate) use config::{Config, Kind, States};
pub(crate) use images::{download as download_images, links as image_links};
pub(crate) use linear::{store_key as store_linear_key, stored as linear_key_stored};

/// `codehead linear-key`: the Linear API key from stdin (never an argument: shell history, `ps`)
/// into the keychain.
pub(crate) fn linear_key_main() -> ! {
    use std::io::BufRead as _;

    eprintln!("Linear API key (linear.app → settings → API), then enter:");

    let mut line = String::new();
    let _ = std::io::stdin().lock().read_line(&mut line);

    if line.trim().is_empty() {
        crate::infra::terminal::fail("0 key read", 2);
    }

    match linear::store_key(&line) {
        Ok(()) => eprintln!("stored: keychain codehead/linear"),
        Err(error) => crate::infra::terminal::fail(&error, 1),
    }

    std::process::exit(0)
}

/// A step of a thread that the tracker hears about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub(crate) enum Phase {
    Started,
    Review,
    Done,
}

impl Phase {
    /// What the tracker shows now (toast text).
    pub(crate) fn label(self) -> &'static str {
        match self {
            Phase::Started => "in progress",
            Phase::Review => "in review",
            Phase::Done => "done",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Issue {
    /// The id the tracker's calls take: `12` (GitHub, GitLab), `ENG-12` (Linear).
    pub id: String,
    pub title: String,
    pub body: String,
    pub url: String,
    /// The tracker's own branch name (Linear's `branchName`); None: codehead makes 1.
    pub branch: Option<String>,
    pub state: String,
    pub author: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Comment {
    pub id: String,
    pub author: String,
    pub body: String,
    /// ISO 8601, as the tracker sends it.
    pub created: String,
}

pub(crate) trait Tracker: Send + Sync {
    fn kind(&self) -> Kind;
    /// The open issues, newest change first.
    fn list(&self) -> Result<Vec<Issue>, String>;
    fn get(&self, id: &str) -> Result<Issue, String>;
    /// The comments of issue ID, oldest first.
    fn comments(&self, id: &str) -> Result<Vec<Comment>, String>;
    fn set_status(&self, id: &str, phase: Phase) -> Result<(), String>;
    fn link_pr(&self, id: &str, url: &str) -> Result<(), String>;

    /// The thread's BRANCH linked to issue ID, made at commit OID (GitHub's "Development" box).
    /// Others: 0 call (Linear links its own branch names, GitLab the MR's `Closes #n`).
    fn link_branch(&self, _id: &str, _branch: &str, _oid: &str) -> Result<(), String> {
        Ok(())
    }

    /// The issue's reference in a commit or PR text that makes the tracker link it.
    fn reference(&self, issue: &Issue) -> String {
        match self.kind() {
            Kind::Github | Kind::Gitlab => format!("Closes #{}", issue.id),
            Kind::Linear => format!("Fixes {}", issue.id),
        }
    }
}

/// The tracker of REPO: its `.codehead/tracker.toml`. None: 0 tracker configured, or a tracker
/// kind another space lists in `mcp` (wall 6: it reaches that space's repos only).
pub(crate) fn open(repo: &Path) -> Option<Box<dyn Tracker>> {
    let config = Config::load(repo)?;
    let spaces = crate::domain::spaces::all();
    let space = crate::domain::spaces::of_dir(&spaces, repo).map(|space| space.id.as_str());
    if !crate::domain::spaces::tool_reaches(&spaces, &config.kind.label().to_lowercase(), space) {
        return None;
    }

    Some(of_config(repo, config))
}

/// The tracker CONFIG names, its calls in REPO.
pub(crate) fn of_config(repo: &Path, config: Config) -> Box<dyn Tracker> {
    let dir = repo.to_path_buf();
    let states = config.states();

    match config.kind {
        Kind::Github => Box::new(github::Github { dir, states }),
        Kind::Gitlab => Box::new(gitlab::Gitlab { dir, states }),
        Kind::Linear => Box::new(linear::Linear {
            team: config.team,
            states,
        }),
    }
}

/// REPO has a tracker configured.
pub(crate) fn configured(repo: &Path) -> bool {
    config_path(repo).is_file()
}

pub(crate) fn config_path(repo: &Path) -> PathBuf {
    repo.join(".codehead").join("tracker.toml")
}

/// The branch name for ISSUE: the tracker's own, else `<prefix>/<id>-<title slug>` (GitHub,
/// GitLab: the id first, as their "create branch" buttons name it).
pub(crate) fn branch_name(issue: &Issue, prefix: &str) -> String {
    if let Some(branch) = issue.branch.as_ref().filter(|branch| !branch.trim().is_empty()) {
        return branch.trim().to_string();
    }

    let slug: String = issue
        .title
        .to_lowercase()
        .chars()
        .map(|char_at| if char_at.is_ascii_alphanumeric() { char_at } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|word| !word.is_empty())
        .take(6)
        .collect::<Vec<_>>()
        .join("-");
    let id = issue.id.to_lowercase();
    let name = if slug.is_empty() { id } else { format!("{id}-{slug}") };

    if prefix.is_empty() {
        name
    } else {
        format!("{prefix}/{name}")
    }
}

/// The string in VALUE, else "".
fn text(value: &serde_json::Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

#[cfg(test)]
#[path = "trackers_tests.rs"]
mod tests;
