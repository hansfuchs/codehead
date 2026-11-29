//! GitLab issues over `glab api` (glab logged in; `:fullpath` = the checkout's project, self-hosted
//! hosts too). Status: labels of the states (scoped labels such as `workflow::doing` work), done
//! closes the issue.

use std::path::PathBuf;

use serde_json::Value;

use super::run::glab;
use super::{Comment, Issue, Kind, Phase, States, Tracker, text};

pub(super) struct Gitlab {
    pub dir: PathBuf,
    pub states: States,
}

impl Gitlab {
    fn issue_path(id: &str) -> String {
        format!("projects/:fullpath/issues/{id}")
    }

    fn update(&self, id: &str, fields: &[String]) -> Result<(), String> {
        let path = Self::issue_path(id);
        let mut args: Vec<&str> = vec!["api", "-X", "PUT", &path];

        for field in fields {
            args.push("-f");
            args.push(field);
        }

        glab(&self.dir, &args).map(|_| ())
    }
}

impl Tracker for Gitlab {
    fn kind(&self) -> Kind {
        Kind::Gitlab
    }

    fn list(&self) -> Result<Vec<Issue>, String> {
        let out = glab(
            &self.dir,
            &[
                "api",
                "projects/:fullpath/issues?state=opened&per_page=100&order_by=updated_at",
            ],
        )?;

        parse_list(&out)
    }

    fn get(&self, id: &str) -> Result<Issue, String> {
        let out = glab(&self.dir, &["api", &Self::issue_path(id)])?;
        let value: Value = serde_json::from_str(&out).map_err(|error| format!("glab: {error}"))?;

        Ok(issue_of(&value))
    }

    fn comments(&self, id: &str) -> Result<Vec<Comment>, String> {
        let path = format!(
            "{}/notes?sort=asc&order_by=created_at&per_page=100",
            Self::issue_path(id)
        );
        let out = glab(&self.dir, &["api", &path])?;

        parse_comments(&out)
    }

    fn set_status(&self, id: &str, phase: Phase) -> Result<(), String> {
        let label = self.states.name(phase);
        let before = self.states.before(phase);
        let mut fields = Vec::new();

        if !label.is_empty() {
            fields.push(format!("add_labels={label}"));
        }

        if !before.is_empty() && before != label {
            fields.push(format!("remove_labels={before}"));
        }

        if phase == Phase::Done {
            fields.push("state_event=close".into());
        }

        if fields.is_empty() {
            return Ok(());
        }

        self.update(id, &fields)
    }

    fn link_pr(&self, id: &str, url: &str) -> Result<(), String> {
        let path = format!("{}/notes", Self::issue_path(id));
        let body = format!("body=MR: {url}");

        glab(&self.dir, &["api", "-X", "POST", &path, "-f", &body]).map(|_| ())
    }
}

pub(super) fn parse_list(out: &str) -> Result<Vec<Issue>, String> {
    let value: Value = serde_json::from_str(out).map_err(|error| format!("glab: {error}"))?;

    Ok(value
        .as_array()
        .map_or_default(|items| items.iter().map(issue_of).collect()))
}

pub(super) fn issue_of(value: &Value) -> Issue {
    Issue {
        id: value["iid"].as_u64().map_or_default(|number| number.to_string()),
        title: text(&value["title"]),
        body: text(&value["description"]),
        url: text(&value["web_url"]),
        branch: None,
        state: text(&value["state"]),
        author: text(&value["author"]["username"]),
    }
}

/// The notes of an issue; GitLab's system notes (label changes, mentions) stay out.
pub(super) fn parse_comments(out: &str) -> Result<Vec<Comment>, String> {
    let value: Value = serde_json::from_str(out).map_err(|error| format!("glab: {error}"))?;
    let notes = value.as_array().cloned().unwrap_or_default();

    Ok(notes
        .iter()
        .filter(|note| !note["system"].as_bool().unwrap_or(false))
        .map(|note| Comment {
            id: note["id"].as_u64().map_or_default(|number| number.to_string()),
            author: text(&note["author"]["username"]),
            body: text(&note["body"]),
            created: text(&note["created_at"]),
        })
        .collect())
}
