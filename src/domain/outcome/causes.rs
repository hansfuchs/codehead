//! What a check found, from the formats codehead knows: cargo, clippy, tsc, eslint, pytest.
//! Equal errors are 1 cause with every place.

use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

/// 1 thing that is wrong, everywhere it is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Cause {
    pub title: String,
    pub help: String,
    pub places: Vec<Place>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Place {
    pub file: String,
    pub line: usize,
    /// The line of code, or what a test expected.
    pub code: String,
}

/// Lines below an error that still belong to it.
const REACH: usize = 14;

fn pattern(cell: &'static OnceLock<Regex>, text: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(text).expect("valid regex"))
}

/// The causes in OUTPUT, in its order. Empty: no known format.
pub(crate) fn causes(output: &str) -> Vec<Cause> {
    let lines: Vec<&str> = output.lines().collect();
    let mut found: Vec<Cause> = Vec::new();
    let mut file = "";

    for (i, line) in lines.iter().enumerate() {
        if is_path(line) {
            file = line.trim();
        }

        let cause = rust_error(&lines, i)
            .or_else(|| rust_panic(&lines, i))
            .or_else(|| typescript(line))
            .or_else(|| eslint(line, file))
            .or_else(|| pytest(line, &lines));

        if let Some(cause) = cause {
            join(&mut found, cause);
        }
    }

    found
}

/// CAUSE into FOUND: the one with the same title gets its places.
fn join(found: &mut Vec<Cause>, cause: Cause) {
    let Some(known) = found.iter_mut().find(|known| known.title == cause.title) else {
        found.push(cause);
        return;
    };

    for place in cause.places {
        if !known.places.contains(&place) {
            known.places.push(place);
        }
    }

    if known.help.is_empty() {
        known.help = cause.help;
    }
}

/// `error[E0308]: …` and the `--> file:line:column` below it.
fn rust_error(lines: &[&str], i: usize) -> Option<Cause> {
    static HEAD: OnceLock<Regex> = OnceLock::new();
    static ARROW: OnceLock<Regex> = OnceLock::new();

    let head = pattern(&HEAD, r"^error(?:\[\w+\])?: (.+)$").captures(lines[i].trim_end())?;
    let title = head[1].to_string();
    let summary = ["could not compile", "aborting due to", "test failed", "recipe "];
    if summary.iter().any(|start| title.starts_with(start)) {
        return None;
    }

    let below = &lines[i + 1..lines.len().min(i + REACH)];
    let arrow = pattern(&ARROW, r"^\s*--> (.+?):(\d+)(?::\d+)?$");
    let (at, place) = below
        .iter()
        .enumerate()
        .find_map(|(at, line)| Some((at, arrow.captures(line)?)))?;
    let number = place[2].to_string();

    let code = below[at..]
        .iter()
        .find_map(|line| line.trim_start().strip_prefix(&number)?.trim_start().strip_prefix('|'))
        .map(|code| code.trim_start().trim_start_matches("/ ").trim().to_string());

    let help = below
        .iter()
        .take_while(|line| !line.trim().is_empty())
        .find_map(|line| line.trim().strip_prefix("= help: "))
        .filter(|help| !help.starts_with("for further information"));

    Some(Cause {
        title,
        help: help.unwrap_or_default().to_string(),
        places: vec![Place {
            file: place[1].to_string(),
            line: number.parse().unwrap_or(0),
            code: code.unwrap_or_default(),
        }],
    })
}

/// `thread 'name' panicked at file:line:column:` and the message below it.
fn rust_panic(lines: &[&str], i: usize) -> Option<Cause> {
    static PANIC: OnceLock<Regex> = OnceLock::new();

    let panic =
        pattern(&PANIC, r"^thread '(.+?)'(?: \(\d+\))? panicked at (.+?):(\d+):\d+:?$").captures(lines[i].trim())?;
    let test = panic[1].rsplit("::").next().unwrap_or_default().replace('_', " ");

    Some(Cause {
        title: test,
        help: String::new(),
        places: vec![Place {
            file: panic[2].to_string(),
            line: panic[3].parse().unwrap_or(0),
            code: expected(&lines[i + 1..]),
        }],
    })
}

/// What an assert wanted: `expected 3, got 2`, else its message.
fn expected(below: &[&str]) -> String {
    let value = |side: &str| {
        below
            .iter()
            .take(6)
            .find_map(|line| line.trim().strip_prefix(side))
            .map(str::trim)
    };

    let first = below.first().map_or_default(|line| line.trim());

    match (value("left:"), value("right:")) {
        (Some(left), Some(right)) if !first.contains("!=") => format!("expected {right}, got {left}"),
        _ => first.to_string(),
    }
}

/// `src/a.ts(12,5): error TS2322: …` or `src/a.ts:12:5 - error TS2322: …`.
fn typescript(line: &str) -> Option<Cause> {
    static ERROR: OnceLock<Regex> = OnceLock::new();

    let error = pattern(&ERROR, r"^(\S+?)(?:\((\d+),\d+\): |:(\d+):\d+ - )error TS\d+: (.+)$").captures(line.trim())?;
    let number = error.get(2).or_else(|| error.get(3))?;

    Some(at(&error[4], &error[1], number.as_str()))
}

/// `  12:5  error  message  rule` below the line with the path.
fn eslint(line: &str, file: &str) -> Option<Cause> {
    static ERROR: OnceLock<Regex> = OnceLock::new();

    let error = pattern(&ERROR, r"^\s+(\d+):\d+\s+error\s+(.+?)(?:\s{2,}\S+)?$").captures(line)?;

    (!file.is_empty()).then(|| at(&error[2], file, &error[1]))
}

/// `FAILED tests/a.py::test_name - AssertionError: …`, the line from `tests/a.py:12: AssertionError`.
fn pytest(line: &str, lines: &[&str]) -> Option<Cause> {
    let (id, message) = line.trim().strip_prefix("FAILED ")?.split_once(" - ")?;
    let (file, test) = id.split_once("::")?;
    let start = format!("{file}:");
    let number = lines
        .iter()
        .find_map(|line| line.strip_prefix(&start)?.split(':').next()?.parse().ok())
        .unwrap_or(0);

    Some(Cause {
        title: test
            .rsplit("::")
            .next()
            .unwrap_or(test)
            .trim_start_matches("test_")
            .replace('_', " "),
        help: String::new(),
        places: vec![Place {
            file: file.to_string(),
            line: number,
            code: message.to_string(),
        }],
    })
}

fn at(title: &str, file: &str, line: &str) -> Cause {
    Cause {
        title: title.to_string(),
        help: String::new(),
        places: vec![Place {
            file: file.to_string(),
            line: line.parse().unwrap_or(0),
            code: String::new(),
        }],
    }
}

/// A line of nothing but a path: eslint prints it above the errors of the file.
fn is_path(line: &str) -> bool {
    let line = line.trim_end();

    line.contains('/') && line.contains('.') && !line.contains(' ') && !line.contains(':')
}

/// (passed, failed) of a test OUTPUT: cargo's `test result:` lines summed, else the last line
/// with a count (`=== 2 failed, 10 passed ===`, `Tests: 1 failed, 5 passed`).
pub(crate) fn test_counts(output: &str) -> Option<(usize, usize)> {
    let cargo: Vec<(usize, usize)> = output
        .lines()
        .filter(|line| line.trim_start().starts_with("test result:"))
        .filter_map(line_counts)
        .collect();
    if cargo.is_empty() {
        return output.lines().rev().find_map(line_counts);
    }

    Some(
        cargo
            .iter()
            .fold((0, 0), |sum, count| (sum.0 + count.0, sum.1 + count.1)),
    )
}

fn line_counts(line: &str) -> Option<(usize, usize)> {
    static COUNT: OnceLock<Regex> = OnceLock::new();

    let mut counts = (None, None);

    for count in pattern(&COUNT, r"\b(\d+) (passed|failed)\b").captures_iter(line) {
        let number = count[1].parse().ok();

        if &count[2] == "passed" {
            counts.0 = number;
        } else {
            counts.1 = number;
        }
    }

    match counts {
        (None, None) => None,
        (passed, failed) => Some((passed.unwrap_or(0), failed.unwrap_or(0))),
    }
}

#[cfg(test)]
#[path = "outcome_causes_tests.rs"]
mod tests;
