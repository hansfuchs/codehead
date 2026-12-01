//! GitLab merge requests over the glab CLI: the list only (the merge tab's detail view reads
//! GitHub). Every call blocks: the callers run them off the UI thread.

use std::process::Command;
use std::time::Duration;

use serde_json::Value;

use crate::infra::gh::{Item, Listing, PrRef, Provider, State, absorb, iso};

/// A glab call's deadline.
const GLAB_MAX: Duration = Duration::from_secs(60);

/// glab ARGS: its stdout. Err: why it failed. 0 call in the setup tutorial (tests: the PR list
/// starts 0 read there).
fn glab(args: &[&str]) -> Result<String, String> {
    if crate::infra::tutorial::active().is_some() {
        return Err("tutorial: 0 GitLab calls".into());
    }

    let mut command = Command::new("glab");

    command.args(args);
    crate::infra::process::run(command, None, GLAB_MAX)
        .map_err(|error| format!("glab: {error}"))?
        .text("glab", GLAB_MAX)
}

fn api(path: &str) -> Result<Value, String> {
    serde_json::from_str(&glab(&["api", path])?).map_err(|error| format!("glab: {error}"))
}

/// glab is installed and logged in.
pub(crate) fn connected() -> bool {
    glab(&["auth", "status"]).is_ok()
}

fn names(value: &Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|user| user["username"].as_str())
        .map(str::to_string)
        .collect()
}

fn parse_items(value: &Value) -> Vec<Item> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|request| {
            let text = |key: &str| request[key].as_str().unwrap_or_default().to_string();

            // `group/project!12`
            let (repo, _) = request["references"]["full"].as_str()?.rsplit_once('!')?;
            let draft = request["draft"].as_bool().unwrap_or(false);

            let state = match request["state"].as_str()? {
                "merged" => State::Merged,
                "closed" | "locked" => State::Closed,
                _ if draft => State::Draft,
                _ => State::Open,
            };

            Some(Item {
                pr: PrRef::new(repo, request["iid"].as_u64()?),
                provider: Provider::GitLab,
                title: text("title"),
                url: text("web_url"),
                state,
                created: iso(&text("created_at")),
                updated: iso(&text("updated_at")),
                head: text("source_branch"),
                author: request["author"]["username"].as_str().unwrap_or_default().to_string(),
                assignees: names(&request["assignees"]),
                requested: names(&request["reviewers"]),
                review: String::new(),
                involved: false,
            })
        })
        .collect()
}

/// The list of GitLab: the viewer's merge requests, the ones assigned to them or that wait for
/// their review, the open ones of each group they belong to. A group GitLab refuses: skipped.
pub(crate) fn listing() -> Result<Listing, String> {
    let login = api("user")?["username"].as_str().ok_or("glab: 0 login")?.to_string();
    let order = "order_by=updated_at&per_page=100";
    let mut items = Vec::new();

    for scope in [
        "scope=created_by_me".to_string(),
        "scope=assigned_to_me".to_string(),
        format!("scope=all&reviewer_username={login}"),
    ] {
        let found = api(&format!("merge_requests?{scope}&state=all&{order}"))?;

        absorb(&mut items, parse_items(&found), true);
    }

    let groups = api("groups?min_access_level=10&top_level_only=true&per_page=100").unwrap_or_default();
    let mut orgs = Vec::new();

    for group in groups.as_array().into_iter().flatten() {
        let (Some(id), Some(path)) = (group["id"].as_u64(), group["full_path"].as_str()) else {
            continue;
        };

        orgs.push(path.to_string());

        if let Ok(found) = api(&format!("groups/{id}/merge_requests?scope=all&state=opened&{order}")) {
            absorb(&mut items, parse_items(&found), false);
        }
    }

    Ok(Listing {
        items,
        me: vec![login],
        orgs,
        providers: vec![Provider::GitLab],
        blocked: Vec::new(),
        ..Listing::default()
    })
}

#[cfg(test)]
#[path = "glab_tests.rs"]
mod tests;
