//! Web research: what it searched for and the pages it opened; pages it only saw are a count.

use std::collections::HashSet;

use ratatui::text::Span;
use serde_json::Value;

use super::Site;
use super::body::Body;
use super::row::{Closed, Verdict, counted};
use crate::features::chat::run::{Call, Run};
use crate::ui::theme;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Link {
    title: String,
    url: String,
}

/// The results the search tool lists: `Links: [{"title":…,"url":…}]`, more than 1 list.
fn links(output: &str) -> Vec<Link> {
    let lists = output.split("Links: ").skip(1).filter_map(|rest| {
        serde_json::Deserializer::from_str(rest)
            .into_iter::<Vec<Value>>()
            .next()?
            .ok()
    });

    lists
        .flatten()
        .filter_map(|link| {
            Some(Link {
                title: link["title"].as_str().unwrap_or_default().to_string(),
                url: link["url"].as_str()?.to_string(),
            })
        })
        .collect()
}

fn is_search(call: &Call) -> bool {
    !call.text("query").is_empty()
}

/// The page CALL opened.
fn opened(call: &Call) -> &str {
    if is_search(call) { "" } else { call.text("url") }
}

/// `conductor.build/…/scripts` of URL.
fn place(url: &str) -> String {
    let bare = url.split_once("://").map_or(url, |(_, rest)| rest);
    let bare = bare.split(['?', '#']).next().unwrap_or(bare).trim_end_matches('/');
    let parts: Vec<&str> = bare.split('/').collect();

    match parts.as_slice() {
        [host] => (*host).to_string(),
        [host, page] => format!("{host}/{page}"),
        [host, .., page] => format!("{host}/…/{page}"),
        [] => String::new(),
    }
}

pub(super) fn closed(site: &Site<'_>, run: &Run) -> Closed {
    let queries: Vec<&str> = run
        .calls
        .iter()
        .filter(|call| is_search(call))
        .map(|call| call.text("query"))
        .collect();
    let pages: Vec<&str> = run.calls.iter().map(opened).filter(|url| !url.is_empty()).collect();
    let running = site.running(run);

    let row = if queries.is_empty() {
        let names: Vec<String> = pages.iter().map(|url| place(url)).collect();

        Closed::new(if running { "reading" } else { "read" }, names.join(", "))
    } else {
        let verb = if running { "searching" } else { "searched" };

        Closed::new(verb, format!("the web: {}", queries.join(", ")))
    };

    if running {
        return row.verdict(Verdict::Runs);
    }

    if let Some(words) = run.last().and_then(|call| call.ended().words()) {
        return row.stands(words);
    }

    match (queries.len(), pages.len()) {
        (0, _) => row,
        (_, 0) => {
            // the log cuts a long search: its links are counted in the whole output, if kept
            let found: usize = run
                .calls
                .iter()
                .map(|call| links(&call.whole(&site.thread.id)).len())
                .sum();

            if found == 0 {
                row
            } else {
                row.fact(counted(found, "result"))
            }
        }
        (_, count) => row.fact(format!("{} read", counted(count, "page"))),
    }
}

pub(super) fn body(site: &Site<'_>, run: &Run, body: &mut Body<'_, '_>) {
    let results: Vec<(&str, Vec<Link>)> = run
        .calls
        .iter()
        .filter(|call| is_search(call))
        .map(|call| (call.text("query"), links(&call.whole(&site.thread.id))))
        .collect();
    let opened: Vec<&str> = run.calls.iter().map(opened).filter(|url| !url.is_empty()).collect();
    let mut shown: HashSet<&str> = HashSet::new();
    let mut unread: HashSet<&str> = HashSet::new();

    for (query, links) in &results {
        let (read, seen): (Vec<&Link>, Vec<&Link>) = links.iter().partition(|link| opened.contains(&link.url.as_str()));

        unread.extend(seen.iter().map(|link| link.url.as_str()));
        body.line(vec![Span::styled((*query).to_string(), theme::text())]);

        for link in read.into_iter().filter(|link| shown.insert(&link.url)) {
            page(&link.url, &link.title, body);
        }

        body.gap();
    }

    let pages: Vec<&str> = opened.into_iter().filter(|url| !shown.contains(url)).collect();

    if !pages.is_empty() && !results.is_empty() {
        body.label("from elsewhere");
    }

    for url in &pages {
        page(url, "", body);
    }

    if !unread.is_empty() {
        if !pages.is_empty() {
            body.gap();
        }

        body.label(format!("{} it did not open", counted(unread.len(), "more result")));
    }
}

fn page(url: &str, title: &str, body: &mut Body<'_, '_>) {
    let place = place(url);
    let wide = Span::raw(place.as_str()).width();

    body.field(
        "",
        vec![
            Span::styled(format!("{place:<28}  "), theme::fg(theme::pal().info())),
            Span::styled(title.to_string(), theme::muted()),
        ],
    );
    body.link(super::row::VERB, super::row::VERB + wide, url.to_string());
}

#[cfg(test)]
#[path = "chat_sections_web_tests.rs"]
mod tests;
