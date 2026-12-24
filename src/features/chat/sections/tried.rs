//! Trying something out: what the agent wanted to know, then what came out, as label and value.

use ratatui::text::Span;

use super::Site;
use super::body::Body;
use super::edited::{self, short};
use super::row::{Closed, Verdict, counted, one_line};
use super::shell::{OUTPUT, said, trouble};
use crate::domain::outcome::{handed, is_scratch};
use crate::features::chat::run::{Call, Run};
use crate::ui::theme;

/// Rows of an output that is no list of results.
const TAIL: usize = 12;

/// 1 line of a list of results; an empty VALUE: the head of a group.
#[derive(Debug, PartialEq, Eq)]
struct Finding {
    label: String,
    value: String,
}

/// LINE as label and value: `slowest: 18 ms`, `slowest   18 ms`, `slowest = 18 ms`.
fn finding(line: &str) -> Option<Finding> {
    let line = line.trim();
    let of = |(label, value): (&str, &str)| Finding {
        label: label.trim().to_string(),
        value: value.trim().to_string(),
    };

    if let Some(head) = line.strip_suffix(':').filter(|head| head.len() < 40) {
        return Some(of((head, "")));
    }

    let found = line
        .split_once(": ")
        .or_else(|| line.split_once("   "))
        .or_else(|| line.split_once(" = "))
        .or_else(|| line.split_once('\t'))
        .map(of)?;
    let code = |text: &str| text.contains(['{', '}', ';', '(', '/', '"']);

    (!found.label.is_empty() && !found.value.is_empty() && found.label.chars().count() < 40 && !code(&found.label))
        .then_some(found)
}

/// The results in OUTPUT. None: a line of it is something else.
fn findings(output: &str) -> Option<Vec<Finding>> {
    let lines: Vec<&str> = output.lines().filter(|line| !line.trim().is_empty()).collect();
    if lines.len() < 2 || lines.len() > 60 {
        return None;
    }

    let found: Vec<Finding> = lines.into_iter().map(finding).collect::<Option<_>>()?;

    (found.iter().filter(|result| !result.value.is_empty()).count() > 1).then_some(found)
}

/// What CALL tries: the agent's sentence, the first comment of the script, its language.
fn title(run: &Run, call: &Call) -> String {
    if call.command().is_empty() {
        return short(call.text("file_path"));
    }

    if !call.text("description").is_empty() {
        return said(call);
    }

    let Some((program, script)) = handed(call.command()) else {
        return if is_scratch(&run.class.same) {
            short(&run.class.same)
        } else {
            said(call)
        };
    };

    let comment = script
        .lines()
        .take(3)
        .filter(|line| !line.starts_with("#!"))
        .find_map(|line| {
            ["# ", "// ", "\"\"\""]
                .iter()
                .find_map(|sign| line.trim().strip_prefix(sign))
        })
        .map(|line| line.trim_matches(['"', ' ']))
        .filter(|line| line.len() > 3);

    comment.map_or_else(|| format!("a {program} script"), one_line)
}

pub(super) fn closed(site: &Site<'_>, run: &Run) -> Closed {
    let Some(last) = run.last() else {
        return Closed::new("tried", "");
    };

    if site.running(run) {
        return Closed::new("trying", title(run, last)).verdict(Verdict::Runs);
    }

    let row = Closed::new("tried", title(run, last));

    if last.command().is_empty() && last.ended().words().is_none() {
        return row.fact("written, not run");
    }

    let row = if last.ended().failed() {
        row.quote(&trouble(last.logged()))
    } else {
        row
    };

    if let Some(words) = last.ended().words() {
        return row.stands(words);
    }

    // the log may be cut: the body reads its findings from the whole output too
    let results = findings(&last.whole(&site.thread.id))
        .map_or(0, |found| found.iter().filter(|one| !one.value.is_empty()).count());

    match (results, last.read(&site.thread.id).lines) {
        (0, 0) => row.fact("no output"),
        (0, lines) => row.fact(counted(lines, "line")),
        _ => row.fact(counted(results, "result")),
    }
}

pub(super) fn body(site: &Site<'_>, run: &Run, body: &mut Body<'_, '_>) {
    let Some(last) = run.last() else { return };

    if last.command().is_empty() {
        edited::body(site, run, body);
        return;
    }

    let output = last.whole(&site.thread.id);

    let Some(found) = findings(&output) else {
        body.output(OUTPUT + run.calls.len() - 1, last, TAIL);
        return;
    };

    let wide = found
        .iter()
        .filter(|one| !one.value.is_empty())
        .map(|one| Span::raw(one.label.as_str()).width())
        .max()
        .unwrap_or(0)
        .min(body.room() / 2);

    for (i, one) in found.iter().enumerate() {
        if one.value.is_empty() && i > 0 {
            body.gap();
        }

        if one.value.is_empty() {
            body.line(vec![Span::styled(one.label.clone(), theme::text())]);
            continue;
        }

        body.line(vec![
            Span::styled(format!("{:<wide$}   ", one.label), theme::muted()),
            Span::styled(one.value.clone(), theme::text()),
        ]);
    }
}

#[cfg(test)]
#[path = "chat_sections_tried_tests.rs"]
mod tests;
