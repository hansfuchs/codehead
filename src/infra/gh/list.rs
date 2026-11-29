//! The pull request list: the viewer's own PRs (every repo, every state), the PRs that involve
//! the viewer, the PRs of the repos of the viewer's account and orgs (open ones first). GitHub's
//! search reads them: 0 call per repo, a repo with 0 PRs never shows.

use std::collections::HashMap;

use super::requests::{gh, graphql};
use super::{Item, PrRef, State, Value, iso, json, nodes};

/// Where a pull request lives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub(crate) enum Provider {
    #[default]
    GitHub,
    GitLab,
}

impl Provider {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Provider::GitHub => "GitHub",
            Provider::GitLab => "GitLab",
        }
    }
}

/// A read of the list: the PRs, and who reads them.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Listing {
    pub items: Vec<Item>,
    /// The viewer's logins (1 per provider).
    pub me: Vec<String>,
    /// The orgs (GitLab: top-level groups) the viewer belongs to.
    pub orgs: Vec<String>,
    /// The providers that answered.
    pub providers: Vec<Provider>,
    /// Orgs of the viewer the token has 0 access to (SAML SSO): 0 PRs of them in the list.
    pub blocked: Vec<String>,
}

const FIELDS: &str = "number title url state isDraft createdAt updatedAt headRefName reviewDecision author{login} repository{nameWithOwner} assignees(first:10){nodes{login}} reviewRequests(first:10){nodes{requestedReviewer{... on User{login}}}}";

/// Open PRs of a space: pages of 100.
const OPEN_PAGES: usize = 2;

fn logins<'node>(nodes_of: &'node Value, at: impl Fn(&'node Value) -> &'node Value) -> Vec<String> {
    nodes(nodes_of)
        .filter_map(|node| at(node)["login"].as_str())
        .map(str::to_string)
        .collect()
}

pub(super) fn parse_items(value: &Value) -> Vec<Item> {
    nodes(value)
        .filter_map(|node| {
            let text = |key: &str| node[key].as_str().unwrap_or_default().to_string();

            Some(Item {
                pr: PrRef::new(node["repository"]["nameWithOwner"].as_str()?, node["number"].as_u64()?),
                provider: Provider::GitHub,
                title: text("title"),
                url: text("url"),
                state: State::of(&text("state"), node["isDraft"].as_bool().unwrap_or(false)),
                created: iso(&text("createdAt")),
                updated: iso(&text("updatedAt")),
                head: text("headRefName"),
                author: node["author"]["login"].as_str().unwrap_or_default().to_string(),
                assignees: logins(&node["assignees"], |assignee| assignee),
                requested: logins(&node["reviewRequests"], |request| &request["requestedReviewer"]),
                review: text("reviewDecision"),
                involved: false,
            })
        })
        .collect()
}

/// The PRs GitHub's search finds for TEXT, max. PAGES x 100.
fn search(text: &str, pages: usize) -> Result<Vec<Item>, String> {
    let query = format!(
        "query($q:String!,$after:String){{search(query:$q,type:ISSUE,first:100,after:$after){{pageInfo{{hasNextPage endCursor}} nodes{{... on PullRequest{{{FIELDS}}}}}}}}}"
    );
    let mut out = Vec::new();
    let mut after = Value::Null;

    for _ in 0..pages.max(1) {
        let data = graphql(&query, &[("q", json!(text)), ("after", after.clone())])?;
        let page = &data["search"]["pageInfo"];

        out.extend(parse_items(&data["search"]));

        if page["hasNextPage"] != true {
            break;
        }

        after = page["endCursor"].clone();
    }

    Ok(out)
}

/// MORE into ITEMS: a PR once (its 1st read stays), INVOLVED set on every PR of MORE.
pub(crate) fn absorb(items: &mut Vec<Item>, more: Vec<Item>, involved: bool) {
    let mut seen: HashMap<(Provider, PrRef), usize> = items
        .iter()
        .enumerate()
        .map(|(i, item)| ((item.provider, item.pr.clone()), i))
        .collect();

    for mut item in more {
        item.involved |= involved;

        let key = (item.provider, item.pr.clone());

        if let Some(&i) = seen.get(&key) {
            items[i].involved |= involved;
            continue;
        }

        seen.insert(key, items.len());
        items.push(item);
    }
}

/// The viewer's orgs that are not among ORGS. REST lists every org of the viewer, GraphQL (the
/// search too) only the ones the token has access to: an org with SAML SSO needs its own grant.
fn blocked_orgs(orgs: &[String]) -> Vec<String> {
    gh(&["api", "user/orgs", "--jq", ".[].login"], None)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|org| !org.is_empty() && !orgs.iter().any(|known| known.eq_ignore_ascii_case(org)))
        .map(str::to_string)
        .collect()
}

/// The list of GitHub: the viewer's PRs (max. PAGES x 100), the PRs that involve the viewer, the
/// PRs of the account's and each org's repos. An org GitHub refuses (SSO): skipped.
pub(crate) fn listing(pages: usize) -> Result<Listing, String> {
    let viewer = graphql("query{viewer{login organizations(first:100){nodes{login}}}}", &[])?;
    let login = viewer["viewer"]["login"].as_str().ok_or("gh: 0 login")?.to_string();
    let orgs = logins(&viewer["viewer"]["organizations"], |org| org);
    let mut items = Vec::new();

    absorb(&mut items, search("author:@me is:pr sort:updated-desc", pages)?, true);
    absorb(&mut items, search("involves:@me is:pr sort:updated-desc", 1)?, true);

    for space in std::iter::once(&login).chain(&orgs) {
        let open = search(&format!("user:{space} is:pr is:open sort:updated-desc"), OPEN_PAGES);
        let recent = search(&format!("user:{space} is:pr sort:updated-desc"), 1);

        for found in [open, recent].into_iter().flatten() {
            absorb(&mut items, found, false);
        }
    }

    let blocked = blocked_orgs(&orgs);

    Ok(Listing {
        items,
        me: vec![login],
        orgs,
        providers: vec![Provider::GitHub],
        blocked,
    })
}
