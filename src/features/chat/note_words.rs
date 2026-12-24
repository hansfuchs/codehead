//! The words of the lines between messages.

use super::clock;

pub(super) fn in_sub(sub: &str) -> String {
    let title = sub.lines().next().unwrap_or_default();

    if title.is_empty() {
        String::new()
    } else {
        format!("in “{title}” ")
    }
}

/// `back at 14:31`; another day: `back on Tuesday at 09:00`.
pub(super) fn back_at(at: u64, since: u64) -> String {
    use crate::domain::chat::{day, weekday};

    if day(at) == day(since) {
        format!("back at {}", clock(at))
    } else {
        format!("back on {} at {}", weekday(at), clock(at))
    }
}

pub(super) fn waited(ms: u64) -> String {
    let minutes = ms / 60_000;

    match (minutes / 60, minutes % 60) {
        (0, 0) => "a moment".into(),
        (0, minutes) => format!("{minutes}m"),
        (hours, minutes) => format!("{hours}h {minutes:02}m"),
    }
}

/// `lint is red, the checks are older than the last edit` of the gate's `lint ✗, checks stale`.
pub(super) fn unproven_sentence(unproven: &str) -> String {
    unproven
        .split(", ")
        .filter(|part| !part.is_empty())
        .map(|part| match part {
            "checks stale" => "the checks are older than the last edit".to_string(),
            "checks run" => "codehead is still checking".to_string(),
            "checks never ran" => "no check has run yet".to_string(),
            _ => part
                .split_once(" ✗")
                .map_or_else(|| part.to_string(), |(name, _)| red_words(&[name])),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// `lint is red`, `lint and tests are red`.
pub(super) fn red_words(names: &[&str]) -> String {
    let one = names.len() == 1 && names[0] != "tests";

    format!("{} {} red", listed(names), if one { "is" } else { "are" })
}

/// `ada, bob and eve`.
pub(super) fn listed(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_string(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// The names of a `listed` text.
pub(super) fn names_in(list: &str) -> impl Iterator<Item = &str> {
    list.split(", ").flat_map(|part| part.split(" and "))
}

/// Who edited and which files, of an edits SUMMARY (`owner: src/a.rs:4, b.rs (new), +3 more · @bob: Makefile`).
pub(super) fn edited_by(summary: &str) -> (Vec<&str>, Vec<&str>, usize) {
    let (mut authors, mut names, mut more) = (Vec::new(), Vec::new(), 0);

    for edits in summary.split(" · ") {
        let (who, files) = edits.split_once(": ").unwrap_or(("owner", edits));

        authors.push(who);
        more += files.split(", ").filter_map(more_files).sum::<usize>();
        names.extend(
            files
                .split(", ")
                .filter(|part| more_files(part).is_none())
                .filter_map(file_name),
        );
    }

    (authors, names, more)
}

fn more_files(part: &str) -> Option<usize> {
    part.strip_prefix('+')?.strip_suffix(" more")?.parse().ok()
}

/// The file's name in PART; `12-14` is one more place in the file before it.
fn file_name(part: &str) -> Option<&str> {
    let path = part.split([':', ' ']).next()?;
    let place = path.chars().all(|letter| letter.is_ascii_digit() || letter == '-');

    if place { None } else { path.rsplit('/').next() }
}

/// The network in an error text.
pub(super) fn offline(message: &str) -> bool {
    [
        "ENOTFOUND",
        "ECONNREFUSED",
        "ECONNRESET",
        "ETIMEDOUT",
        "EAI_AGAIN",
        "Can't reach",
        "Connection error",
        "fetch failed",
    ]
    .iter()
    .any(|sign| message.contains(sign))
}
