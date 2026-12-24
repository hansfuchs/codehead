//! Work given to a subagent: what it does now; ended, its own rows and its report.

use std::path::Path;

use ratatui::text::{Line, Span};
use serde_json::Value;

use super::Site;
use super::body::Body;
use super::edited::cut_part;
use super::row::{Closed, Verdict, clock_text, counted, one_line};
use super::shell::{OUTPUT, said};
use crate::domain::outcome::{Sort, class};
use crate::features::chat::run::{Call, Run};
use crate::features::chat::{Drawn, Hit, Sub, memo};
use crate::ui::markdown::Row;
use crate::ui::theme;

/// Rows of a report an open section shows.
const REPORT: usize = 12;
/// The part of the rest of the report.
const REST: usize = 90_020;
/// A transcript over this is not read for its rows.
const LARGE: u64 = 20 << 20;

fn sub<'fold>(site: &Site<'fold>, run: &Run) -> Option<&'fold Sub> {
    let id = &run.last()?.id;

    site.thread.subs.iter().find(|sub| sub.id == *id)
}

/// The subagent of RUN is still at work, also one in the background.
fn works(site: &Site<'_>, run: &Run) -> bool {
    site.running(run) || sub(site, run).is_some_and(Sub::running)
}

fn report(site: &Site<'_>, run: &Run) -> String {
    let told = sub(site, run).map_or("", |sub| sub.result.as_str());

    if told.is_empty() {
        run.last()
            .map_or_default(|call| call.whole(&site.thread.id).to_string())
    } else {
        told.to_string()
    }
}

pub(super) fn closed(site: &Site<'_>, run: &Run) -> Closed {
    let Some(last) = run.last() else {
        return Closed::new("delegated", "");
    };

    let what = match last.text("description") {
        "" => said(last),
        text => text.to_string(),
    };

    let row = Closed::new("delegated", what);

    if works(site, run) {
        return row.verdict(Verdict::Runs);
    }

    if let Some(words) = last.ended().words() {
        return row.stands(words);
    }

    let told = sub(site, run).map_or("", |sub| sub.result.as_str());

    // the line count of a cut output comes from its mark: 0 disk read for a closed row
    let count = if told.is_empty() {
        last.read(&site.thread.id).lines
    } else {
        told.lines().count()
    };

    match count {
        0 => row.fact("no report"),
        count => row.fact(format!("report of {}", counted(count, "line"))),
    }
}

pub(super) fn body(site: &Site<'_>, run: &Run, body: &mut Body<'_, '_>) {
    if let Some(sub) = sub(site, run) {
        steps(sub, body);
    }

    let report = report(site, run);

    if !report.trim().is_empty() {
        told(&report, body);
    } else if let Some(call) = run.last() {
        body.output(OUTPUT, call, 3);
    }
}

/// What SUB did, 1 row per sort of work.
fn steps(sub: &Sub, body: &mut Body<'_, '_>) {
    if sub.transcript.is_empty() {
        return;
    }

    let prefix = body.prefix(2);
    let size = std::fs::metadata(&sub.transcript).map_or(0, |meta| meta.len());
    let id = format!("{} {} {size}", sub.transcript, sub.end);
    let rows = memo::read(&id, body.site.width, &prefix, || did(&sub.transcript, &prefix));

    if !rows.is_empty() {
        body.rows.extend(rows);
        body.gap();
    }
}

fn told(report: &str, body: &mut Body<'_, '_>) {
    let fenced = super::json::pretty(report).map(|text| format!("```json\n{text}\n```"));
    let rows = memo::markdown(fenced.as_deref().unwrap_or(report), body.site.width, &body.prefix(2));

    cut_part(body, REST, rows, REPORT);
}

/// Subagent INDEX ended after its row was out of sight: its own row (KEY opens it).
pub(in crate::features::chat) fn draw_sub(site: &Site<'_>, drawn: &mut Drawn, index: usize, key: usize) {
    let Some(sub) = site.thread.subs.get(index) else { return };
    let open = site.fold.run(key);
    let lines = sub.result.trim().lines().count();
    let row = Closed::new("delegated", sub.description.clone());

    let mut row = match sub.state.as_deref() {
        Some("stopped") => row.stands("you stopped"),
        Some("lost") => row.quote(&one_line(&sub.result)).stands("no report"),
        Some("failed") => row.quote(&one_line(&sub.result)).stands("failed"),
        _ if lines == 0 => row.fact("no report"),
        _ => row.fact(format!("report of {}", counted(lines, "line"))),
    };

    row.time = clock_text(sub.end.saturating_sub(sub.start));
    drawn.hits.insert(drawn.rows.len(), Hit::Run(key));
    drawn.rows.push(row.row(&site.margin, site.width, open));

    let mut body = Body::new(site, key);

    if open {
        body.gap();
        steps(sub, &mut body);
        told(&sub.result, &mut body);
        body.trim();
    }

    if sub.state.as_deref() == Some("lost") {
        let at = body.rows.len();
        let what = format!("↻ pick up: {} goes on from where it stopped", sub.master);

        body.line(vec![Span::styled(what, theme::accent())]);
        body.hits.push((at, Hit::PickUp(index)));
    }

    body.finish(drawn);
}

/// What the subagent did, from its TRANSCRIPT: 1 row per sort of work.
fn did(transcript: &str, prefix: &[Span<'static>]) -> Vec<Row> {
    let small = std::fs::metadata(Path::new(transcript)).is_ok_and(|file| file.len() < LARGE);
    let text = small
        .then(|| std::fs::read_to_string(transcript).ok())
        .flatten()
        .unwrap_or_default();
    let mut count = [0usize; 5];

    for call in text.lines().flat_map(calls) {
        let at = match class(&call.name, &call.input).sort {
            Sort::Looked => 0,
            Sort::Web => 1,
            Sort::Edited => 2,
            Sort::Checked => 3,
            Sort::Hidden => continue,
            _ => 4,
        };

        count[at] += 1;
    }

    ["looked", "searched", "edited", "checked", "ran"]
        .into_iter()
        .zip(["step", "page", "file", "check", "command"])
        .zip(count)
        .filter(|(_, count)| *count > 0)
        .map(|((verb, thing), count)| {
            let label = Span::styled(format!("{verb:<width$}", width = super::row::VERB), theme::muted());
            let what = Span::styled(counted(count, thing), theme::text());

            Row::plain(Line::from([prefix, &[label, what]].concat()))
        })
        .collect()
}

/// The tool calls in LINE of a transcript.
fn calls(line: &str) -> Vec<Call> {
    let value: Value = serde_json::from_str(line).unwrap_or_default();

    value["message"]["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block["type"] == "tool_use")
        .map(|block| Call::new("", block["name"].as_str().unwrap_or_default(), &block["input"], 0))
        .collect()
}
