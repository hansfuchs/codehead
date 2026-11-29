//! The PRs (GitLab: MRs) of a branch, for status back. The forge comes from the checkout's
//! `origin`: github.com → `gh`, else `glab`. Until codehead has its `Forge` trait (stacks), this
//! is the trackers' 1 forge read.

use std::path::Path;

use serde_json::Value;

use super::text;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BranchPr {
    pub url: String,
    pub merged: bool,
    /// Open (not merged, not closed).
    pub open: bool,
}

/// The PRs whose head is BRANCH in the checkout DIR, every state.
pub(crate) fn of_branch(dir: &Path, branch: &str) -> Result<Vec<BranchPr>, String> {
    let origin = crate::infra::git::stdout(dir, &["remote", "get-url", "origin"]).unwrap_or_default();

    if crate::infra::gh::repo_of_remote(&origin).is_some() {
        let out = super::run::gh(
            dir,
            &["pr", "list", "--head", branch, "--state", "all", "--json", "url,state"],
        )?;

        return parse_github(&out);
    }

    let path = format!(
        "projects/:fullpath/merge_requests?source_branch={}&state=all&per_page=20",
        encode(branch)
    );
    let out = super::run::glab(dir, &["api", &path])?;

    parse_gitlab(&out)
}

pub(super) fn parse_github(out: &str) -> Result<Vec<BranchPr>, String> {
    let value: Value = serde_json::from_str(out).map_err(|error| format!("gh: {error}"))?;

    Ok(value
        .as_array()
        .into_iter()
        .flatten()
        .map(|pr| BranchPr {
            url: text(&pr["url"]),
            merged: text(&pr["state"]) == "MERGED",
            open: text(&pr["state"]) == "OPEN",
        })
        .collect())
}

pub(super) fn parse_gitlab(out: &str) -> Result<Vec<BranchPr>, String> {
    let value: Value = serde_json::from_str(out).map_err(|error| format!("glab: {error}"))?;

    Ok(value
        .as_array()
        .into_iter()
        .flatten()
        .map(|mr| BranchPr {
            url: text(&mr["web_url"]),
            merged: text(&mr["state"]) == "merged",
            open: text(&mr["state"]) == "opened",
        })
        .collect())
}

/// BRANCH for a query string: `/` and the other reserved bytes percent-encoded.
pub(super) fn encode(branch: &str) -> String {
    branch
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
                (byte as char).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}
