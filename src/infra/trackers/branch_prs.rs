//! The PRs (GitLab: MRs) of a branch, for status back; `origin` picks the forge: github.com → `gh`, else `glab`.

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

/// The PRs whose head is BRANCH in the checkout DIR, every state, made since SINCE (unix s): an older one is of
/// other work, one from a stranger's fork only has the same branch name.
pub(crate) fn of_branch(dir: &Path, branch: &str, since: u64) -> Result<Vec<BranchPr>, String> {
    let origin = crate::infra::git::stdout(dir, &["remote", "get-url", "origin"]).unwrap_or_default();

    if crate::infra::gh::repo_of_remote(&origin).is_some() {
        let out = super::run::gh(
            dir,
            &[
                "pr",
                "list",
                "--head",
                branch,
                "--state",
                "all",
                "--json",
                "url,state,createdAt,headRepositoryOwner",
            ],
        )?;
        let remotes = crate::infra::git::stdout(dir, &["remote", "-v"]).unwrap_or_default();

        return parse_github(&out, &owners(&remotes), since);
    }

    let path = format!(
        "projects/:fullpath/merge_requests?source_branch={}&state=all&per_page=20&created_after={}",
        encode(branch),
        crate::infra::gh::iso_of(since)
    );
    let out = super::run::glab(dir, &["api", &path])?;

    parse_gitlab(&out, &origin)
}

/// The GitHub owners of REMOTES (`git remote -v`): the repo and the owner's own forks of it.
fn owners(remotes: &str) -> Vec<String> {
    remotes
        .lines()
        .filter_map(|line| line.split_whitespace().nth(1))
        .filter_map(crate::infra::gh::repo_of_remote)
        .filter_map(|repo| repo.split_once('/').map(|(owner, _)| owner.to_string()))
        .collect()
}

pub(super) fn parse_github(out: &str, owners: &[String], since: u64) -> Result<Vec<BranchPr>, String> {
    let value: Value = serde_json::from_str(out).map_err(|error| format!("gh: {error}"))?;

    Ok(value
        .as_array()
        .into_iter()
        .flatten()
        .filter(|pr| crate::infra::gh::iso(&text(&pr["createdAt"])) >= since)
        .filter(|pr| {
            let head = text(&pr["headRepositoryOwner"]["login"]);

            owners.iter().any(|owner| owner.eq_ignore_ascii_case(&head))
        })
        .map(|pr| BranchPr {
            url: text(&pr["url"]),
            merged: text(&pr["state"]) == "MERGED",
            open: text(&pr["state"]) == "OPEN",
        })
        .collect())
}

pub(super) fn parse_gitlab(out: &str, origin: &str) -> Result<Vec<BranchPr>, String> {
    let path = origin.trim().trim_end_matches(".git");
    let mut names = path.rsplit(['/', ':']);
    let (name, group) = (names.next().unwrap_or_default(), names.next().unwrap_or_default());
    let project = format!("/{group}/{name}/-/");
    let value: Value = serde_json::from_str(out).map_err(|error| format!("glab: {error}"))?;

    Ok(value
        .as_array()
        .into_iter()
        .flatten()
        // `origin` itself can be the owner's fork: its MRs go to another project
        .filter(|mr| mr["source_project_id"] == mr["target_project_id"] || !text(&mr["web_url"]).contains(&project))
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
