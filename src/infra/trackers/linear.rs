//! Linear over its GraphQL API (`curl`), with a personal API key: `$LINEAR_API_KEY`, else the
//! keychain (service `codehead`, account `linear`). Linear's `branchName` names the branch: its
//! GitHub / GitLab integration links the branch and the PR by itself.

use serde_json::{Value, json};

use super::{Comment, Issue, Kind, Phase, States, Tracker, text};

const API: &str = "https://api.linear.app/graphql";

const ISSUE_FIELDS: &str = "identifier title description url branchName state { name } creator { name }";

pub(super) struct Linear {
    /// The team key; empty: the issues assigned to the key's user.
    pub team: String,
    pub states: States,
}

/// The personal API key. Err: neither the env var nor the keychain has it.
pub(crate) fn key() -> Result<String, String> {
    if let Ok(key) = std::env::var("LINEAR_API_KEY")
        && !key.trim().is_empty()
    {
        return Ok(key.trim().to_string());
    }

    keyring::Entry::new("codehead", "linear")
        .and_then(|entry| entry.get_password())
        .map_err(|_| "Linear: 0 API key ($LINEAR_API_KEY or keychain codehead/linear)".to_string())
}

/// The key is set: the env var or the keychain (0 keychain calls in tests).
pub(crate) fn stored() -> bool {
    !crate::infra::gh::test_offline() && key().is_ok()
}

/// The key into the keychain (service `codehead`, account `linear`).
pub(crate) fn store_key(key: &str) -> Result<(), String> {
    if crate::infra::gh::test_offline() {
        return Err("keychain: 0 calls in tests".into());
    }

    keyring::Entry::new("codehead", "linear")
        .and_then(|entry| entry.set_password(key.trim()))
        .map_err(|error| format!("keychain codehead/linear: {error}"))
}

/// QUERY with VARIABLES: the response's `data`. Err: the call failed or GraphQL errors.
fn graphql(query: &str, variables: &Value) -> Result<Value, String> {
    let body = json!({"query": query, "variables": variables}).to_string();
    let out = super::run::post(API, &format!("Authorization: {}", key()?), &body)?;

    data_of(&out)
}

pub(super) fn data_of(out: &str) -> Result<Value, String> {
    let value: Value = serde_json::from_str(out).map_err(|error| format!("Linear: {error}"))?;

    if let Some(first) = value["errors"].as_array().and_then(|errors| errors.first()) {
        return Err(format!("Linear: {}", text(&first["message"])));
    }

    Ok(value["data"].clone())
}

impl Linear {
    fn list_query(&self) -> (String, Value) {
        let open = r#"state: { type: { nin: ["completed", "canceled"] } }"#;

        if self.team.is_empty() {
            let query = format!(
                "query {{ viewer {{ assignedIssues(first: 100, orderBy: updatedAt, filter: {{ {open} }}) {{ nodes {{ {ISSUE_FIELDS} }} }} }} }}"
            );

            return (query, json!({}));
        }

        let query = format!(
            "query($team: String!) {{ issues(first: 100, orderBy: updatedAt, filter: {{ team: {{ key: {{ eq: $team }} }}, {open} }}) {{ nodes {{ {ISSUE_FIELDS} }} }} }}"
        );

        (query, json!({"team": self.team}))
    }

    /// The id of the workflow state for PHASE in issue ID's team: by name, else by type.
    fn state_id(&self, id: &str, phase: Phase) -> Result<String, String> {
        let query = "query($id: String!) { issue(id: $id) { team { states { nodes { id name type } } } } }";
        let data = graphql(query, &json!({"id": id}))?;
        let states = data["issue"]["team"]["states"]["nodes"]
            .as_array()
            .cloned()
            .unwrap_or_default();

        pick_state(&states, self.states.name(phase), phase)
            .ok_or_else(|| format!("Linear: 0 state '{}' in the team", self.states.name(phase)))
    }
}

/// The state of STATES named NAME (any case), else the 1st of PHASE's type.
pub(super) fn pick_state(states: &[Value], name: &str, phase: Phase) -> Option<String> {
    let by_name = states
        .iter()
        .find(|state| !name.is_empty() && text(&state["name"]).eq_ignore_ascii_case(name));

    let kind = match phase {
        Phase::Started | Phase::Review => "started",
        Phase::Done => "completed",
    };

    let by_type = || states.iter().find(|state| text(&state["type"]) == kind);

    by_name.or_else(by_type).map(|state| text(&state["id"]))
}

impl Tracker for Linear {
    fn kind(&self) -> Kind {
        Kind::Linear
    }

    fn list(&self) -> Result<Vec<Issue>, String> {
        let (query, variables) = self.list_query();
        let data = graphql(&query, &variables)?;

        let nodes = if self.team.is_empty() {
            &data["viewer"]["assignedIssues"]["nodes"]
        } else {
            &data["issues"]["nodes"]
        };

        Ok(nodes
            .as_array()
            .map_or_default(|items| items.iter().map(issue_of).collect()))
    }

    fn get(&self, id: &str) -> Result<Issue, String> {
        let query = format!("query($id: String!) {{ issue(id: $id) {{ {ISSUE_FIELDS} }} }}");
        let data = graphql(&query, &json!({"id": id}))?;

        Ok(issue_of(&data["issue"]))
    }

    fn comments(&self, id: &str) -> Result<Vec<Comment>, String> {
        let query = "query($id: String!) { issue(id: $id) { comments(first: 100) { nodes { id body createdAt user { name } } } } }";
        let data = graphql(query, &json!({"id": id}))?;

        Ok(comments_of(&data))
    }

    fn set_status(&self, id: &str, phase: Phase) -> Result<(), String> {
        let state = self.state_id(id, phase)?;
        let query =
            "mutation($id: String!, $state: String!) { issueUpdate(id: $id, input: { stateId: $state }) { success } }";

        graphql(query, &json!({"id": id, "state": state})).map(|_| ())
    }

    fn link_pr(&self, id: &str, url: &str) -> Result<(), String> {
        let query = "mutation($id: String!, $url: String!) { attachmentLinkURL(issueId: $id, url: $url) { success } }";

        graphql(query, &json!({"id": id, "url": url})).map(|_| ())
    }
}

pub(super) fn issue_of(value: &Value) -> Issue {
    Issue {
        id: text(&value["identifier"]),
        title: text(&value["title"]),
        body: text(&value["description"]),
        url: text(&value["url"]),
        branch: Some(text(&value["branchName"])).filter(|branch| !branch.is_empty()),
        state: text(&value["state"]["name"]),
        author: text(&value["creator"]["name"]),
    }
}

/// The comments in DATA (`issue.comments`), oldest first (Linear sends the newest first).
pub(super) fn comments_of(data: &Value) -> Vec<Comment> {
    let nodes = data["issue"]["comments"]["nodes"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut comments: Vec<Comment> = nodes
        .iter()
        .map(|node| Comment {
            id: text(&node["id"]),
            author: text(&node["user"]["name"]),
            body: text(&node["body"]),
            created: text(&node["createdAt"]),
        })
        .collect();

    comments.sort_by(|left, right| left.created.cmp(&right.created));
    comments
}
