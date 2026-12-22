//! Web pages (Claude artifacts, hosted pages of other harnesses) that a thread's agents published or linked.

use std::collections::HashSet;

use crate::domain::outcome;
use crate::engine::store::{Event, Kind};

/// Every subdomain of these is 1 hosted page (or site) of a harness.
const PAGE_DOMAINS: [&str; 3] = [".chatgpt.site", ".grok.me", ".preview.devinapps.com"];
/// This host has 1 page per path.
const PAGE_HOST: &str = "pages.grok.bot";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Page {
    pub url: String,
    /// Empty: 0 title known.
    pub title: String,
    pub agent: String,
    /// The last publish, or the last link to it, unix s.
    pub at: u64,
    /// Who could open it at its last publish, in words. Empty: unknown.
    pub readers: &'static str,
    /// A publish call made it; else an agent only linked it.
    pub made: bool,
}

/// The pages of a thread, read from its events in order.
#[derive(Default)]
pub(crate) struct Pages {
    /// Publish calls without a result yet.
    publishing: HashSet<String>,
    pub found: Vec<Page>,
}

impl Pages {
    pub(crate) fn read(&mut self, event: &Event) {
        let agent = event.agent.clone().unwrap_or_default();
        let at = event.ts / 1000;

        let pages = match &event.kind {
            Kind::Tool { id, name, .. } if makes_page(name) => {
                self.publishing.insert(id.clone());
                return;
            }
            Kind::ToolResult { id, ok, output } if self.publishing.remove(id) && *ok => {
                published(output, agent, at).into_iter().collect()
            }
            Kind::Text { text } => linked(text, &agent, at),
            _ => return,
        };

        for page in pages {
            self.add(page);
        }
    }

    fn add(&mut self, page: Page) {
        let Some(known) = self.found.iter_mut().find(|known| known.url == page.url) else {
            self.found.push(page);
            return;
        };

        // a link to a made page says 0 new about it
        if known.made && !page.made {
            return;
        }

        let title = if page.title.is_empty() {
            std::mem::take(&mut known.title)
        } else {
            page.title.clone()
        };

        *known = Page { title, ..page };
    }
}

/// The page of a publish result.
fn published(output: &str, agent: String, at: u64) -> Option<Page> {
    let page = outcome::page::page(output)?;

    Some(Page {
        url: page_url(&page.url)?,
        title: one_line(&page.title),
        agent,
        at,
        readers: page.readers,
        made: true,
    })
}

/// By name, never by the result's shape: `get_artifact` answers with the same fields.
fn makes_page(tool: &str) -> bool {
    outcome::publishes(tool) || tool.ends_with("artifacts__create_from_type")
}

/// The pages TEXT (markdown) links.
fn linked(text: &str, agent: &str, at: u64) -> Vec<Page> {
    static LINKS: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();

    let links = LINKS.get_or_init(|| {
        regex::Regex::new(r#"(?:\[([^\]\n]+)\]\(<?)?(https?://[^\s<>()\[\]"'`]+)"#).expect("valid regex")
    });

    links
        .captures_iter(text)
        .filter_map(|link| {
            let title = link.get(1).map_or("", |title| title.as_str());
            let title = one_line(title.trim_matches(['*', '_', '`']));

            Some(Page {
                url: page_url(&link[2])?,
                title: if title.contains("://") { String::new() } else { title },
                agent: agent.to_string(),
                at,
                readers: "",
                made: false,
            })
        })
        .collect()
}

/// URL without its share key or the punctuation after it, when it is a hosted page of a harness.
fn page_url(url: &str) -> Option<String> {
    if url.starts_with("https://claude.ai/") {
        return artifact_urls(url.as_bytes()).pop();
    }

    let url = url.trim_end_matches(['.', ',', ';', ':', '!', '?', '*', '_', '|']);
    let (host, path) = url
        .strip_prefix("https://")
        .map(|rest| rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len())))?;
    let host = host.to_ascii_lowercase();

    // `evil.com\@x.grok.me`: a browser goes to evil.com
    let plain = host
        .chars()
        .all(|letter| letter.is_ascii_alphanumeric() || matches!(letter, '-' | '.'));
    let known = PAGE_DOMAINS.iter().any(|domain| host.ends_with(domain)) || (host == PAGE_HOST && path.len() > 1);

    // 1 page, 1 spelling: a bare host has 0 slash
    let path = if path == "/" { "" } else { path };

    (plain && known).then(|| format!("https://{host}{path}"))
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Artifact urls (`https://claude.ai/…artifact/<id>`) in TEXT, the share key (`?sk=…`) left out.
pub(crate) fn artifact_urls(text: &[u8]) -> Vec<String> {
    static RE: std::sync::OnceLock<regex::bytes::Regex> = std::sync::OnceLock::new();

    let re = RE.get_or_init(|| {
        regex::bytes::Regex::new(r"https://claude\.ai/(?:[a-z]+/)?artifact/[A-Za-z0-9_-]{8,}").expect("valid regex")
    });

    let mut urls: Vec<String> = re
        .find_iter(text)
        .map(|found| String::from_utf8_lossy(found.as_bytes()).into_owned())
        .collect();

    urls.sort();
    urls.dedup();

    urls
}

#[cfg(test)]
#[path = "artifacts_tests.rs"]
mod tests;
