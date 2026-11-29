//! Tracker issues ↔ thread chains. An issue attaches to a chain (the threads of 1 root, see
//! `lineage`), never to 1 thread: a handoff keeps the issue. `issues/links.json` in the data dir
//! holds per issue its chain, the phase the tracker heard last, the PRs it got, the comments the
//! owner saw.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::infra::trackers::{Kind, Phase};

mod pick;
mod sync;

pub(crate) use pick::{Pick, fetch};
pub(crate) use sync::{Poll, comments_prompt, poll, start};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Link {
    pub repo: PathBuf,
    pub kind: Kind,
    /// The tracker's issue id (`12`, `ENG-12`).
    pub issue: String,
    pub title: String,
    pub url: String,
    /// The chain's root thread id.
    pub chain: String,
    /// The phase the tracker got last; None: 0 yet.
    #[serde(default)]
    pub phase: Option<Phase>,
    /// The PR URLs the tracker got a link to.
    #[serde(default)]
    pub prs: Vec<String>,
    /// The comment ids the owner saw (in the task, sent or dismissed).
    #[serde(default)]
    pub seen: Vec<String>,
}

fn dir() -> PathBuf {
    crate::engine::data_dir().join("issues")
}

fn path() -> PathBuf {
    dir().join("links.json")
}

/// Every link, oldest first.
pub(crate) fn all() -> Vec<Link> {
    crate::engine::read_record(&path())
}

/// CHANGE on the links, under the lock, then saved.
fn update(change: impl FnOnce(&mut Vec<Link>)) {
    let _ = std::fs::create_dir_all(dir());

    let _ = crate::engine::locked(&dir().join("links.lock"), || {
        let mut links = all();

        change(&mut links);

        let bytes = serde_json::to_vec_pretty(&links).unwrap_or_default();

        crate::engine::write_atomic(&path(), &bytes)
    });
}

fn same_repo(left: &Path, right: &Path) -> bool {
    let canonical = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());

    left == right || canonical(left) == canonical(right)
}

/// The link of issue ID in REPO.
pub(crate) fn of_issue(repo: &Path, id: &str) -> Option<Link> {
    all()
        .into_iter()
        .rev()
        .find(|link| link.issue == id && same_repo(&link.repo, repo))
}

/// The link of chain CHAIN.
pub(crate) fn of_chain(chain: &str) -> Option<Link> {
    all().into_iter().rev().find(|link| link.chain == chain)
}

/// The issue ids of REPO attached to 1 of CHAINS (the chains whose threads exist).
pub(crate) fn with_thread(repo: &Path, chains: &[String]) -> Vec<String> {
    all()
        .into_iter()
        .filter(|link| same_repo(&link.repo, repo) && chains.contains(&link.chain))
        .map(|link| link.issue)
        .collect()
}

/// LINK in place of the issue's earlier one (1 chain per issue: the newest start wins).
pub(crate) fn attach(link: Link) {
    update(|links| {
        links.retain(|other| !(other.issue == link.issue && same_repo(&other.repo, &link.repo)));
        links.push(link);
    });
}

/// CHANGE on the link of CHAIN (if any), saved.
pub(crate) fn change(chain: &str, change: impl FnOnce(&mut Link)) {
    update(|links| {
        if let Some(link) = links.iter_mut().rev().find(|link| link.chain == chain) {
            change(link);
        }
    });
}

/// The comments IDS of CHAIN's issue: seen (sent to the lead or dismissed).
pub(crate) fn mark_seen(chain: &str, ids: &[String]) {
    change(chain, |link| {
        let new: Vec<String> = ids.iter().filter(|id| !link.seen.contains(id)).cloned().collect();

        link.seen.extend(new);
    });
}

/// A short label of LINK: `GitHub #12`, `Linear ENG-12`.
pub(crate) fn label(link: &Link) -> String {
    match link.kind {
        Kind::Github | Kind::Gitlab => format!("{} #{}", link.kind.label(), link.issue),
        Kind::Linear => format!("{} {}", link.kind.label(), link.issue),
    }
}

#[cfg(test)]
#[path = "issues_tests.rs"]
mod tests;
