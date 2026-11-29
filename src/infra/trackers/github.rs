//! GitHub Issues over `gh` (logged in already: 0 auth, 0 setup). Status: start assigns the
//! owner (+ the started label), review sets its label, done closes the issue.

use std::path::PathBuf;

use serde_json::Value;

use super::run::gh;
use super::{Comment, Issue, Kind, Phase, States, Tracker, text};

const LIST_FIELDS: &str = "number,title,body,url,state,author";

pub(super) struct Github {
    pub dir: PathBuf,
    pub states: States,
}

const LINK_BRANCH: &str = "mutation($issue: ID!, $oid: GitObjectID!, $name: String!) { \
    createLinkedBranch(input: {issueId: $issue, oid: $oid, name: $name}) { linkedBranch { id } } }";

impl Tracker for Github {
    fn kind(&self) -> Kind {
        Kind::Github
    }

    /// `createLinkedBranch` at the thread's base commit: the remote branch the thread's push then
    /// fast-forwards (`gh issue develop` branches off the default branch, not the base commit).
    fn link_branch(&self, id: &str, branch: &str, oid: &str) -> Result<(), String> {
        let out = gh(&self.dir, &["issue", "view", id, "--json", "id"])?;
        let value: Value = serde_json::from_str(&out).map_err(|error| format!("gh: {error}"))?;
        let issue = text(&value["id"]);
        let fields = [
            format!("query={LINK_BRANCH}"),
            format!("issue={issue}"),
            format!("oid={oid}"),
            format!("name={branch}"),
        ];
        let mut args = vec!["api", "graphql"];

        for field in &fields {
            args.extend(["-f", field.as_str()]);
        }

        gh(&self.dir, &args).map(|_| ())
    }

    fn list(&self) -> Result<Vec<Issue>, String> {
        let out = gh(
            &self.dir,
            &[
                "issue",
                "list",
                "--state",
                "open",
                "--limit",
                "100",
                "--json",
                LIST_FIELDS,
            ],
        )?;

        parse_list(&out)
    }

    fn get(&self, id: &str) -> Result<Issue, String> {
        let out = gh(&self.dir, &["issue", "view", id, "--json", LIST_FIELDS])?;
        let value: Value = serde_json::from_str(&out).map_err(|error| format!("gh: {error}"))?;

        Ok(issue_of(&value))
    }

    fn comments(&self, id: &str) -> Result<Vec<Comment>, String> {
        let out = gh(&self.dir, &["issue", "view", id, "--json", "comments"])?;

        parse_comments(&out)
    }

    fn set_status(&self, id: &str, phase: Phase) -> Result<(), String> {
        let label = self.states.name(phase);

        if phase == Phase::Started {
            gh(&self.dir, &["issue", "edit", id, "--add-assignee", "@me"])?;
        }

        if !label.is_empty() {
            gh(&self.dir, &["issue", "edit", id, "--add-label", label])?;
        }

        // the label of the phase before: off (review replaces started)
        let before = self.states.before(phase);

        if !before.is_empty() && before != label {
            let _ = gh(&self.dir, &["issue", "edit", id, "--remove-label", before]);
        }

        if phase == Phase::Done {
            gh(&self.dir, &["issue", "close", id])?;
        }

        Ok(())
    }

    fn link_pr(&self, id: &str, url: &str) -> Result<(), String> {
        let body = format!("PR: {url}");

        gh(&self.dir, &["issue", "comment", id, "--body", &body]).map(|_| ())
    }
}

pub(super) fn parse_list(out: &str) -> Result<Vec<Issue>, String> {
    let value: Value = serde_json::from_str(out).map_err(|error| format!("gh: {error}"))?;

    Ok(value
        .as_array()
        .map_or_default(|items| items.iter().map(issue_of).collect()))
}

pub(super) fn issue_of(value: &Value) -> Issue {
    Issue {
        id: value["number"].as_u64().map_or_default(|number| number.to_string()),
        title: text(&value["title"]),
        body: text(&value["body"]),
        url: text(&value["url"]),
        branch: None,
        state: text(&value["state"]).to_lowercase(),
        author: text(&value["author"]["login"]),
    }
}

pub(super) fn parse_comments(out: &str) -> Result<Vec<Comment>, String> {
    let value: Value = serde_json::from_str(out).map_err(|error| format!("gh: {error}"))?;
    let comments = value["comments"].as_array().cloned().unwrap_or_default();

    Ok(comments
        .iter()
        .map(|comment| Comment {
            id: text(&comment["id"]),
            author: text(&comment["author"]["login"]),
            body: text(&comment["body"]),
            created: text(&comment["createdAt"]),
        })
        .collect())
}
