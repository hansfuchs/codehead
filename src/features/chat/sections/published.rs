//! A published page: title, version, who can open it. The versions of 1 page share the row.

use ratatui::text::Span;

use super::Site;
use super::body::Body;
use super::row::{Closed, Verdict, counted};
use super::shell::{OUTPUT, trouble};
use crate::domain::outcome::page::{Page, page};
use crate::features::chat::clock;
use crate::features::chat::run::{Call, Run};
use crate::ui::theme;

fn title(call: &Call, page: Option<&Page>) -> String {
    let given = [page.map_or("", |page| page.title.as_str()), call.text("title")];

    given
        .into_iter()
        .find(|title| !title.is_empty())
        .unwrap_or("a page")
        .to_string()
}

/// `version 11, only you`.
fn facts(page: &Page) -> String {
    let version = if page.version > 0 {
        format!("version {}", page.version)
    } else {
        String::new()
    };

    [version.as_str(), page.readers]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

pub(super) fn closed(site: &Site<'_>, run: &Run) -> Closed {
    let Some(last) = run.last() else {
        return Closed::new("published", "");
    };

    let before = run.calls.iter().rev().find_map(|call| page(call.logged()));
    let page = page(last.logged());

    if site.running(run) {
        return Closed::new("publishing", title(last, before.as_ref())).verdict(Verdict::Runs);
    }

    if let Some(words) = last.ended().words() {
        return Closed::new("ran", format!("publish {}", title(last, before.as_ref())))
            .quote(&trouble(last.logged()))
            .stands(words);
    }

    let row = Closed::new("published", title(last, page.as_ref()));

    Closed {
        lit: true,
        ..match &page {
            Some(page) => row.fact(facts(page)),
            None => row,
        }
    }
}

/// The files CALL sent.
fn sent(call: &Call) -> Vec<&str> {
    call.input["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|file| file["as"].as_str())
        .collect()
}

pub(super) fn body(run: &Run, body: &mut Body<'_, '_>) {
    let Some(last) = run.last() else { return };

    let Some(now) = page(last.logged()) else {
        body.output(OUTPUT + run.calls.len() - 1, last, 8);
        return;
    };

    if !now.url.is_empty() {
        let shown = now.url.trim_start_matches("https://").to_string();
        let wide = Span::raw(shown.as_str()).width();

        body.field("page", vec![Span::styled(shown, theme::fg(theme::pal().info()))]);
        body.link(super::row::VERB, super::row::VERB + wide, now.url.clone());
    }

    let sent = sent(last);

    if !sent.is_empty() {
        let names = if sent.len() > 6 {
            counted(sent.len(), "file")
        } else {
            sent.join(", ")
        };

        body.field("sent", vec![Span::styled(names, theme::text())]);
    }

    let older = run.calls.iter().rev().skip(1);

    for (i, (call, before)) in older
        .filter_map(|call| Some((call, page(call.logged())?)))
        .take(5)
        .enumerate()
    {
        let text = format!("{}, at {}", facts(&before), clock(call.end));

        body.field(
            if i == 0 { "before" } else { "" },
            vec![Span::styled(text, theme::text())],
        );
    }
}
