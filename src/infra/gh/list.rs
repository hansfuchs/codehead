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
    /// The searches that failed (their PRs are missing): the errors. 0 in the cache: an old
    /// failure is no news.
    #[serde(skip)]
    pub failed: Vec<String>,
    /// Unix s: the read started (a refresh asks for the PRs updated since).
    pub read_at: u64,
    /// Unix s: the last full read without a failed search (0: none).
    pub full_at: u64,
}

pub(super) const FIELDS: &str = "number title url state isDraft createdAt updatedAt headRefName reviewDecision author{login} repository{nameWithOwner} assignees(first:10){nodes{login}} reviewRequests(first:10){nodes{requestedReviewer{... on User{login}}}}";

/// Pages of the open PRs of a space: 25, then 100 each (max. 225 PRs).
const OPEN_PAGES: usize = 3;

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

/// ERROR is GitHub's gateway giving up on a slow search (HTTP 502, 503, 504): a 2nd try often
/// gets through.
pub(super) fn transient(error: &str) -> bool {
    ["HTTP 502", "HTTP 503", "HTTP 504"]
        .iter()
        .any(|code| error.contains(code))
}

/// PRs per later search page. Time grows with the page (gh-bench, `author:@me`): 25 PRs 3.2 s,
/// 100 PRs 8.9 s; GitHub's gateway drops a page after ~10 s (HTTP 502).
const PAGE: u64 = 100;

/// PRs of a search's 1st page (the list shows them in ~3 s, not ~9 s), and of each page after a
/// dropped one.
const SMALL_PAGE: u64 = 25;

/// A search's PRs as they arrive: the list shows them before the slower searches end.
pub(crate) type Part<'part> = &'part (dyn Fn(Vec<Item>) + Sync);

/// 1 page of TEXT after AFTER, FIRST PRs. A page the gateway drops (`transient`): 1 more try
/// with `SMALL_PAGE` PRs, SHRUNK set (the search's next pages small too).
fn search_page(text: &str, after: &Value, first: u64, shrunk: &mut bool) -> Result<Value, String> {
    let query = format!(
        "query($q:String!,$after:String,$first:Int!){{search(query:$q,type:ISSUE,first:$first,after:$after){{pageInfo{{hasNextPage endCursor}} nodes{{... on PullRequest{{{FIELDS}}}}}}}}}"
    );
    let vars = |first: u64| [("q", json!(text)), ("after", after.clone()), ("first", json!(first))];

    match graphql(&query, &vars(first)) {
        Err(error) if transient(&error) => {
            *shrunk = true;
            graphql(&query, &vars(SMALL_PAGE))
        }
        read => read,
    }
}

/// The PRs GitHub's search finds for TEXT, max. PAGES pages; each page's PRs to `page_read` as it
/// arrives. A later page that fails: the PRs of the pages before stay (the next full read tries
/// again).
fn search(text: &str, pages: usize, page_read: &dyn Fn(&[Item])) -> Result<Vec<Item>, String> {
    let mut out = Vec::new();
    let mut after = Value::Null;
    let mut shrunk = false;

    for page in 0..pages.max(1) {
        let first = if page == 0 || shrunk { SMALL_PAGE } else { PAGE };

        let data = match search_page(text, &after, first, &mut shrunk) {
            Ok(data) => data,
            Err(_) if page > 0 => break,
            Err(error) => return Err(error),
        };

        let info = &data["search"]["pageInfo"];
        let items = parse_items(&data["search"]);

        page_read(&items);
        out.extend(items);

        if info["hasNextPage"] != true {
            break;
        }

        after = info["endCursor"].clone();
    }

    Ok(out)
}

/// The PRs of 1 search, 1 page: the ones the list's filters show, while the full read runs.
pub(crate) fn search_prs(text: &str) -> Result<Vec<Item>, String> {
    search(text, 1, &|_| {})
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

/// 1 search of the list.
pub(super) struct Search {
    pub text: String,
    pub pages: usize,
    /// Its PRs involve the viewer.
    pub involved: bool,
}

/// The searches of the list, in the order their PRs join it (a PR's 1st read stays): the viewer's
/// own (max. PAGES x 100), the ones that involve the viewer, per space the open ones and the
/// latest.
pub(super) fn searches(login: &str, orgs: &[String], pages: usize) -> Vec<Search> {
    let one = |text: String, pages: usize, involved: bool| Search { text, pages, involved };
    let mut out = vec![
        one("author:@me is:pr sort:updated-desc".into(), pages, true),
        one("involves:@me is:pr sort:updated-desc".into(), 1, true),
    ];

    for space in std::iter::once(login).chain(orgs.iter().map(String::as_str)) {
        out.push(one(
            format!("user:{space} is:pr is:open sort:updated-desc"),
            OPEN_PAGES,
            false,
        ));
        out.push(one(format!("user:{space} is:pr sort:updated-desc"), 1, false));
    }

    out
}

/// The PRs of ONE, each page to PART too.
fn searched(one: &Search, part: Part) -> Result<Vec<Item>, String> {
    let page_read = |items: &[Item]| {
        part(
            items
                .iter()
                .cloned()
                .map(|mut item| {
                    item.involved = one.involved;
                    item
                })
                .collect(),
        );
    };

    search(&one.text, one.pages, &page_read)
}

/// The reads of SEARCHES into 1 list. Err: every search failed (its 1st error). A failed
/// search costs only its PRs: its error joins the failed ones.
pub(super) fn gather(
    searches: &[Search],
    reads: Vec<Result<Vec<Item>, String>>,
) -> Result<(Vec<Item>, Vec<String>), String> {
    let mut items = Vec::new();
    let mut failed = Vec::new();

    for (one, read) in searches.iter().zip(reads) {
        match read {
            Ok(more) => absorb(&mut items, more, one.involved),
            Err(error) => failed.push(error),
        }
    }

    if !searches.is_empty() && failed.len() == searches.len() {
        return Err(failed.swap_remove(0));
    }

    Ok((items, failed))
}

/// The list of GitHub: the viewer's PRs (max. PAGES x 100), the PRs that involve the viewer, the
/// PRs of the account's and each org's repos. The searches run side by side: the read takes as
/// long as its slowest search, not as all of them; each search's PRs go to PART as it ends. An
/// org GitHub refuses (SSO): skipped.
pub(super) fn listing(pages: usize, part: Part) -> Result<Listing, String> {
    let viewer = graphql("query{viewer{login organizations(first:100){nodes{login}}}}", &[])?;
    let login = viewer["viewer"]["login"].as_str().ok_or("gh: 0 login")?.to_string();
    let orgs = logins(&viewer["viewer"]["organizations"], |org| org);
    let searches = searches(&login, &orgs, pages);

    let (reads, blocked) = std::thread::scope(|scope| {
        let running: Vec<_> = searches
            .iter()
            .map(|one| scope.spawn(move || searched(one, part)))
            .collect();
        let blocked = blocked_orgs(&orgs);
        let reads = running
            .into_iter()
            .map(|read| read.join().unwrap_or_else(|_| Err("gh: search crashed".into())))
            .collect();

        (reads, blocked)
    });

    let (items, failed) = gather(&searches, reads)?;

    Ok(Listing {
        items,
        me: vec![login],
        orgs,
        providers: vec![Provider::GitHub],
        blocked,
        failed,
        ..Listing::default()
    })
}
