//! Looking around: the first search, then how many files; open, every step in order.

use std::path::Path;

use ratatui::text::Span;

use super::Site;
use super::body::{Body, place_url};
use super::edited::short;
use super::row::{Closed, Verdict, counted, one_line};
use super::shell::{OUTPUT, trouble};
use crate::domain::outcome::command::programs;
use crate::domain::outcome::ended::Ended;
use crate::domain::outcome::is_scratch;
use crate::domain::outcome::{first_words, reads_of, search_of};
use crate::features::chat::call_diff::from_checkout;
use crate::features::chat::run::{Call, Run};
use crate::ui::graphics::{Kind, kind};
use crate::ui::theme;

/// Steps an open trail shows before the rest is 1 line.
const STEPS: usize = 12;
/// The part that holds the rest of the steps.
const REST: usize = 90_010;

pub(super) struct Step {
    /// `searched`, `read`, `saw`.
    word: &'static str,
    /// The search, the file.
    what: String,
    /// `21 hits`, `60 to 130`, `not found`.
    note: String,
}

/// What a step calls the file PATH: a throwaway one is its name.
fn local(path: &str) -> String {
    if is_scratch(path) {
        short(path)
    } else {
        from_checkout(path)
    }
}

fn is_picture(path: &str) -> bool {
    matches!(kind(Path::new(path)), Some(Kind::Image))
}

/// Why the look CALL failed.
fn why(call: &Call) -> String {
    let said = trouble(call.logged());
    let gone = ["not found", "no such file", "does not exist"];

    if said.is_empty() {
        "failed".into()
    } else if gone.iter().any(|words| said.to_lowercase().contains(words)) {
        "not found".into()
    } else {
        said
    }
}

/// The steps of CALL, its output on the disk of THREAD.
fn steps_of(call: &Call, thread: &str) -> Vec<Step> {
    let missing = match call.ended() {
        Ended::Code(code) if *code > 1 => why(call),
        Ended::Failed => why(call),
        ended => ended.words().filter(|_| !ended.failed()).unwrap_or_default(),
    };

    let one = |word, what: String, note: String| {
        vec![Step {
            word,
            what,
            note: if missing.is_empty() { note } else { missing.clone() },
        }]
    };

    match call.name.as_str() {
        "Grep" | "Glob" => one("searched", spoken(call.text("pattern")), hits(call, thread)),
        "Read" => one("read", local(call.text("file_path")), range(call)),
        _ if !call.command().is_empty() => shell_steps(call, thread, &missing),
        _ => {
            let summary = super::super::call_summary(&call.name, &call.input);

            one(
                "saw",
                if summary.is_empty() { shell_name(call) } else { summary },
                String::new(),
            )
        }
    }
}

fn shell_name(call: &Call) -> String {
    call.name.rsplit("__").next().unwrap_or_default().replace('_', " ")
}

fn shell_steps(call: &Call, thread: &str, missing: &str) -> Vec<Step> {
    let programs = programs(call.command());
    let searches = programs.iter().filter_map(search_of).count();
    let alone = searches == 1 && programs.len() == 1;
    let mut steps = Vec::new();

    for program in &programs {
        let found = || if alone { hits(call, thread) } else { String::new() };

        steps.extend(search_of(program).map(|what| Step {
            word: "searched",
            what: spoken(&what),
            note: found(),
        }));
        steps.extend(reads_of(program).into_iter().map(|(file, lines)| Step {
            word: "read",
            what: local(&file),
            note: if missing.is_empty() { lines } else { missing.to_string() },
        }));
    }

    if steps.is_empty() {
        let names: Vec<String> = programs.iter().map(|program| first_words(program, 3)).collect();
        let description = call.text("description");

        steps.push(Step {
            word: "saw",
            what: if description.is_empty() {
                names.join(", ")
            } else {
                description.into()
            },
            note: missing.to_string(),
        });
    }

    steps
}

/// PATTERN as the owner would say it: its first alternative, 0 regex signs, how many others.
fn spoken(pattern: &str) -> String {
    let pattern = pattern.replace("\\|", "|");
    let mut others = pattern.split('|').filter(|other| !other.trim().is_empty());
    let first = others.next().unwrap_or_default();

    let first = ["\\b", "\\s*", "\\s+", ".*", "\\w+", "\\"]
        .iter()
        .zip(["", " ", " ", " … ", "…", ""])
        .fold(first.to_string(), |text, (sign, word)| text.replace(sign, word));
    let first = one_line(first.trim_matches(['^', '$', '*', '(', ' ']));

    match others.count() {
        0 => first,
        more => format!("{first} and {more} more"),
    }
}

/// `21 hits` of a search that ended.
fn hits(call: &Call, thread: &str) -> String {
    if call.running() || matches!(call.ended(), Ended::Code(code) if *code > 1) {
        return String::new();
    }

    let empty = ["No files found", "No matches found"]
        .iter()
        .any(|none| call.logged().starts_with(none));
    let count = if empty { 0 } else { call.read(thread).lines };

    counted(count.saturating_sub(usize::from(is_counted(call.logged()))), "hit")
}

/// OUTPUT starts with the line `Found 12 files`.
fn is_counted(output: &str) -> bool {
    let mut words = output.split_whitespace();

    words.next() == Some("Found")
        && words.next().is_some_and(|count| count.parse::<usize>().is_ok())
        && words.next().is_some_and(|what| what.starts_with("file"))
}

/// The lines of a file the agent did not read whole.
fn range(call: &Call) -> String {
    let number = |key: &str| call.input[key].as_u64();

    match (number("offset"), number("limit")) {
        (None, None) => String::new(),
        (from, Some(limit)) => {
            let from = from.unwrap_or(1).max(1);

            format!("{from} to {}", from + limit - 1)
        }
        (Some(from), None) => format!("from {from}"),
    }
}

/// The steps of RUN, 1 for the same step twice in a row.
fn all(run: &Run, thread: &str) -> Vec<Step> {
    let mut steps: Vec<Step> = run.calls.iter().flat_map(|call| steps_of(call, thread)).collect();

    steps.dedup_by(|step, before| step.word == before.word && step.what == before.what && step.note == before.note);

    steps
}

/// What WORD was done to, each thing once.
fn each(steps: &[Step], word: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();

    for step in steps.iter().filter(|step| step.word == word) {
        if !found.contains(&step.what) {
            found.push(step.what.clone());
        }
    }

    found
}

/// `6 files, 4 searches`.
pub(super) fn counts(run: &Run) -> String {
    let steps = all(run, "");
    let files = each(&steps, "read").len();
    let searches = each(&steps, "searched").len();

    let parts: Vec<String> = [(files, "file"), (searches, "search")]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, thing)| match (count, thing) {
            (1, _) | (_, "file") => counted(count, thing),
            _ => counted(count, "searche"),
        })
        .collect();

    if parts.is_empty() {
        counted(steps.len(), "step")
    } else {
        parts.join(", ")
    }
}

/// ` in chat, ui`: the folders of FILES, at most 2.
fn folders(files: &[String]) -> String {
    let mut names: Vec<&str> = files
        .iter()
        .filter_map(|file| file.rsplit('/').nth(1))
        .filter(|name| !name.is_empty())
        .collect();

    names.sort_unstable();
    names.dedup();

    if names.is_empty() || names.len() > 2 {
        return String::new();
    }

    format!(" in {}", names.join(", "))
}

pub(super) fn closed(site: &Site<'_>, run: &Run) -> Closed {
    let row = Closed::new("looked", object(&all(run, &site.thread.id)));

    if site.running(run) {
        return Closed {
            verb: Span::styled("looking", theme::muted()),
            ..row.verdict(Verdict::Runs)
        };
    }

    row
}

fn object(steps: &[Step]) -> String {
    let files = each(steps, "read");
    let searches = each(steps, "searched");
    let pictures = files.iter().filter(|file| is_picture(file)).count();
    if searches.is_empty() && pictures == files.len() && pictures > 0 {
        return match pictures {
            1 => format!("at {}", short(&files[0])),
            count => format!("at {}", counted(count, "picture")),
        };
    }

    let through = match files.len() {
        0 => String::new(),
        1 if searches.is_empty() => return format!("at {}", short(&files[0])),
        1 => format!("at {}", short(&files[0])),
        count if searches.is_empty() => format!("through {}{}", counted(count, "file"), folders(&files)),
        count => format!("through {}", counted(count, "file")),
    };

    match (searches.as_slice(), through.is_empty()) {
        ([], true) => steps.last().map_or_else(String::new, |step| step.what.clone()),
        ([], false) => through,
        ([only], true) => format!("for {only}"),
        ([first, second], true) => format!("for {first} and {second}"),
        ([first, rest @ ..], true) => format!("for {first} and {} more", rest.len()),
        ([first, ..], false) => format!("for {first}, then {through}"),
    }
}

pub(super) fn body(site: &Site<'_>, run: &Run, body: &mut Body<'_, '_>) {
    steps(site, run, body);

    // a listing is its output, a search or a read is its name
    if all(run, "").iter().any(|step| step.word != "saw") {
        return;
    }

    for (i, call) in run.calls.iter().enumerate() {
        body.gap();
        body.output(OUTPUT + i, call, STEPS);
    }
}

/// The steps of RUN in BODY, in their order.
pub(super) fn steps(site: &Site<'_>, run: &Run, body: &mut Body<'_, '_>) {
    let mut steps = all(run, &site.thread.id);
    let open = body.is_open(REST, false);

    let rest = if steps.len() > STEPS + 1 && !open {
        steps.split_off(STEPS).len()
    } else {
        0
    };

    let wide = steps
        .iter()
        .map(|step| Span::raw(step.what.as_str()).width())
        .max()
        .unwrap_or(0);
    let wide = wide.min(body.room().saturating_sub(30).max(16));
    let mut word = "";

    for step in &steps {
        let label = if step.word == word { "" } else { step.word };

        word = step.word;
        body.field(
            label,
            vec![
                Span::styled(format!("{:<wide$}  ", fitted(&step.what, wide)), theme::text()),
                Span::styled(step.note.clone(), theme::muted()),
            ],
        );

        if step.word == "read" && step.what.contains('/') {
            link(body, step, wide);
        }
    }

    if rest > 0 {
        body.more(REST, false, &counted(rest, "more step"));
    } else if steps.len() > STEPS + 1 {
        body.more(REST, true, "");
    }
}

/// The end of TEXT in WIDE columns: of a path the name says more than its folders.
fn fitted(text: &str, wide: usize) -> String {
    let letters = text.chars().count();
    if letters <= wide {
        return text.to_string();
    }

    let tail: String = text.chars().skip(letters + 1 - wide.max(1)).collect();

    format!("…{tail}")
}

fn link(body: &mut Body<'_, '_>, step: &Step, wide: usize) {
    let line = step.note.split(' ').find_map(|word| word.parse().ok()).unwrap_or(0);
    let shown = Span::raw(fitted(&step.what, wide)).width();

    body.link(super::row::VERB, super::row::VERB + shown, place_url(&step.what, line));
}

#[cfg(test)]
#[path = "chat_sections_trail_tests.rs"]
mod tests;
