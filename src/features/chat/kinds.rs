//! What a run does: explore (read, search), change (edit, write), check (tests, lints, builds).
//! A run row names its result (`2 of 12 tests failed`), 0 tool names.

use super::{Call, Line, Row, Span, Thread, theme};
use ratatui::style::Style;
use std::fmt::Write as FormatWrite;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RunKind {
    Explore,
    Change,
    Check,
    Other,
}

/// How a check ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Pending,
    Passed,
    Failed,
}

const EXPLORE: [&str; 6] = ["Read", "Grep", "Glob", "WebFetch", "WebSearch", "ToolSearch"];
const CHANGE: [&str; 4] = ["Edit", "Write", "MultiEdit", "NotebookEdit"];
/// Runners that check on their own: `pytest`, `npx tsc`.
const RUNNERS: [&str; 12] = [
    "pytest", "jest", "vitest", "tsc", "eslint", "ruff", "mypy", "rspec", "phpunit", "nextest", "biome", "tidy",
];
/// Tools that check with one of `TASKS`: `cargo test`, `pnpm run lint`.
const TOOLS: [&str; 9] = ["cargo", "just", "make", "npm", "pnpm", "yarn", "bun", "go", "deno"];
const TASKS: [&str; 12] = [
    "test",
    "check",
    "clippy",
    "fmt",
    "build",
    "lint",
    "vet",
    "bench",
    "perf",
    "typecheck",
    "nextest",
    "tidy",
];
/// Most words of a command before its runner (`uv run python -m pytest`).
const RUNNER_WORDS: usize = 5;
pub(super) const PEEK_LINES: usize = 4;
const FAILURE_MARKS: [&str; 6] = ["FAILED", "error", "panicked", "assert", "failed", "Error"];

/// What a call is and how it ended, read from its input and output 1 time (a draw reads it per
/// row): a new output drops it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Facts(std::cell::OnceCell<Fact>);

#[derive(Clone, Debug)]
struct Fact {
    kind: RunKind,
    command: Option<String>,
    verdict: Verdict,
    detail: String,
}

fn fact(call: &Call) -> &Fact {
    call.facts.0.get_or_init(|| {
        let command = bash_check(call);
        let name = call.name.as_str();

        let kind = if EXPLORE.contains(&name) {
            RunKind::Explore
        } else if CHANGE.contains(&name) {
            RunKind::Change
        } else if command.is_some() {
            RunKind::Check
        } else {
            RunKind::Other
        };

        let (verdict, detail) = if command.is_some() {
            output_verdict(call)
        } else {
            (Verdict::Pending, String::new())
        };

        Fact {
            kind,
            command,
            verdict,
            detail,
        }
    })
}

/// The turn of CALL is over and its output never came: a check says so, 0 `runs` for good.
pub(super) fn cut_off(call: &mut Call) {
    fact(call);

    if let Some(fact) = call.facts.0.get_mut()
        && fact.command.is_some()
    {
        fact.detail = "interrupted".into();
    }
}

pub(crate) fn kind_of(call: &Call) -> RunKind {
    fact(call).kind
}

/// The check a Bash CALL runs: `cargo test --test tidy` of `cd x && cargo test --test tidy | tail`.
pub(crate) fn check_command(call: &Call) -> Option<String> {
    fact(call).command.clone()
}

/// How check CALL ended, in words: `2 of 12 tests failed`, `12 tests passed`, `3 errors`.
pub(crate) fn verdict(call: &Call) -> (Verdict, String) {
    let fact = fact(call);

    (fact.verdict, fact.detail.clone())
}

fn bash_check(call: &Call) -> Option<String> {
    if call.name != "Bash" {
        return None;
    }

    let command = call.input["command"].as_str()?;

    command
        .split(['|', ';', '\n'])
        .flat_map(|part| part.split("&&"))
        .find_map(check_of)
}

fn check_of(part: &str) -> Option<String> {
    let words: Vec<&str> = part
        .split_whitespace()
        .skip_while(|word| word.contains('=') && !word.starts_with('-'))
        .collect();
    let head = &words[..words.len().min(RUNNER_WORDS)];
    let base = |word: &str| word.rsplit('/').next().unwrap_or_default().to_string();

    let alone = head.iter().any(|word| RUNNERS.contains(&base(word).as_str()));
    let tool = head.first().is_some_and(|word| TOOLS.contains(&base(word).as_str()));

    let task = head.iter().skip(1).any(|word| {
        TASKS
            .iter()
            .any(|task| word == task || word.starts_with(&format!("{task}:")))
    });

    (alone || tool && task).then(|| words.join(" ").chars().take(48).collect())
}

fn output_verdict(call: &Call) -> (Verdict, String) {
    let Some((ok, output)) = &call.output else {
        return (Verdict::Pending, "runs".into());
    };
    if let Some((passed, failed)) = test_counts(output) {
        return if failed > 0 {
            (
                Verdict::Failed,
                format!(
                    "{failed} of {} failed",
                    crate::domain::naming::counted(passed + failed, "test")
                ),
            )
        } else if *ok {
            (
                Verdict::Passed,
                format!("{} passed", crate::domain::naming::counted(passed, "test")),
            )
        } else {
            (Verdict::Failed, "failed".into())
        };
    }

    let errors = output.lines().filter(|line| compiler_error(line)).count();

    match (errors, ok) {
        (0, true) => (Verdict::Passed, "passed".into()),
        (0, false) => (Verdict::Failed, "failed".into()),
        (1, _) => (Verdict::Failed, "1 error".into()),
        _ => (Verdict::Failed, format!("{errors} errors")),
    }
}

/// `error[E0308]: …`, `error: …`: 0 summary lines (`error: could not compile`).
fn compiler_error(line: &str) -> bool {
    let line = line.trim_start();

    (line.starts_with("error[") || line.starts_with("error:"))
        && !line.contains("could not compile")
        && !line.contains("aborting due to")
        && !line.contains("test failed")
}

/// (passed, failed) of a test OUTPUT: cargo's `test result:` lines summed, else the last line
/// with a count (`=== 2 failed, 10 passed ===`, `Tests: 1 failed, 5 passed`).
fn test_counts(output: &str) -> Option<(usize, usize)> {
    let counts: Vec<(usize, usize)> = output.lines().filter_map(line_counts).collect();
    let cargo: Vec<(usize, usize)> = output
        .lines()
        .filter(|line| line.trim_start().starts_with("test result:"))
        .filter_map(line_counts)
        .collect();
    if cargo.is_empty() {
        return counts.last().copied();
    }

    Some(
        cargo
            .iter()
            .fold((0, 0), |sum, count| (sum.0 + count.0, sum.1 + count.1)),
    )
}

fn line_counts(line: &str) -> Option<(usize, usize)> {
    if !line.contains("passed") && !line.contains("failed") {
        return None;
    }

    let words: Vec<&str> = line
        .split(|letter: char| !letter.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();

    let count = |what: &str| {
        words
            .windows(2)
            .find(|pair| pair[1] == what)
            .and_then(|pair| pair[0].parse::<usize>().ok())
    };

    match (count("passed"), count("failed")) {
        (None, None) => None,
        (passed, failed) => Some((passed.unwrap_or(0), failed.unwrap_or(0))),
    }
}

/// The kind of CALLS (a run holds 1 kind), the verdict of its checks.
pub(super) fn run_kind(calls: &[Call]) -> (RunKind, Verdict) {
    let kind = calls.first().map_or(RunKind::Other, kind_of);
    if kind != RunKind::Check {
        return (kind, Verdict::Pending);
    }

    let verdicts: Vec<Verdict> = calls.iter().map(|call| verdict(call).0).collect();

    let all = if verdicts.contains(&Verdict::Failed) {
        Verdict::Failed
    } else if verdicts.contains(&Verdict::Pending) {
        Verdict::Pending
    } else {
        Verdict::Passed
    };

    (kind, all)
}

/// The word before a run row and its color: `check ✗ ` red, `change ` sky; 0 word for `Other`.
pub(super) fn tag(calls: &[Call]) -> (&'static str, Style) {
    let pal = theme::pal();

    match run_kind(calls) {
        (RunKind::Explore, _) => ("explore ", theme::muted()),
        (RunKind::Change, _) => ("change ", Style::default().fg(pal.info())),
        (RunKind::Check, Verdict::Failed) => ("check ✗ ", Style::default().fg(pal.error())),
        (RunKind::Check, Verdict::Passed) => ("check ✓ ", Style::default().fg(pal.success())),
        (RunKind::Check, Verdict::Pending) => ("check ", Style::default().fg(pal.attention())),
        (RunKind::Other, _) => ("", Style::default()),
    }
}

/// What the run of CALLS did, by result: `read rows.rs, mod.rs · 2 searches`,
/// `rows.rs +18 −4`, `cargo test: 2 of 12 tests failed`. None: a run of another kind.
pub(super) fn result_label(calls: &[Call]) -> Option<String> {
    match run_kind(calls).0 {
        RunKind::Explore => Some(explore_label(calls)),
        RunKind::Change => Some(change_label(calls)),
        RunKind::Check => Some(check_label(calls)),
        RunKind::Other => None,
    }
}

fn base(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or_default()
}

/// `a, b, c and 2 more` of NAMES (each 1 time).
fn listed(names: &[String]) -> String {
    let mut unique: Vec<&String> = Vec::new();

    for name in names {
        if !unique.contains(&name) {
            unique.push(name);
        }
    }

    let mut out = unique
        .iter()
        .take(3)
        .map(|name| name.as_str())
        .collect::<Vec<_>>()
        .join(", ");

    if unique.len() > 3 {
        write!(out, " and {} more", unique.len() - 3).unwrap();
    }

    out
}

fn explore_label(calls: &[Call]) -> String {
    let texts = |names: &[&str], key: &str| -> Vec<String> {
        calls
            .iter()
            .filter(|call| names.contains(&call.name.as_str()))
            .map(|call| call.input[key].as_str().unwrap_or_default().to_string())
            .collect()
    };

    let files: Vec<String> = texts(&["Read"], "file_path")
        .iter()
        .map(|path| base(path).to_string())
        .collect();
    let searches = [texts(&["Grep", "Glob"], "pattern"), texts(&["WebSearch"], "query")].concat();
    let pages = texts(&["WebFetch"], "url");
    let tools = texts(&["ToolSearch"], "query");
    let mut parts = Vec::new();

    if !files.is_empty() {
        parts.push(format!("read {}", listed(&files)));
    }

    match searches.as_slice() {
        [] => {}
        [pattern] => parts.push(format!("search {pattern}")),
        many => parts.push(format!("{} searches", many.len())),
    }

    match pages.as_slice() {
        [] => {}
        [url] => parts.push(format!("fetch {url}")),
        many => parts.push(format!("{} pages", many.len())),
    }

    if !tools.is_empty() {
        parts.push(format!(
            "{} tool lookup{}",
            tools.len(),
            if tools.len() == 1 { "" } else { "s" }
        ));
    }

    parts.join(" · ")
}

/// (file, lines added, lines removed) of a change CALL.
fn change_of(call: &Call) -> (String, usize, usize) {
    let text = |value: &serde_json::Value| value.as_str().map_or(0, |text| text.lines().count());
    let input = &call.input;
    let path = input["file_path"].as_str().or_else(|| input["notebook_path"].as_str());
    let file = base(path.unwrap_or_default()).to_string();

    let (added, removed) = match call.name.as_str() {
        "Write" => (text(&input["content"]), 0),
        "MultiEdit" => input["edits"]
            .as_array()
            .into_iter()
            .flatten()
            .fold((0, 0), |sum, edit| {
                (sum.0 + text(&edit["new_string"]), sum.1 + text(&edit["old_string"]))
            }),
        "NotebookEdit" => (text(&input["new_source"]), 0),
        _ => (text(&input["new_string"]), text(&input["old_string"])),
    };

    (file, added, removed)
}

fn change_label(calls: &[Call]) -> String {
    let mut files: Vec<(String, usize, usize)> = Vec::new();

    for (file, added, removed) in calls.iter().map(change_of) {
        if let Some(known) = files.iter_mut().find(|known| known.0 == file) {
            known.1 += added;
            known.2 += removed;
        } else {
            files.push((file, added, removed));
        }
    }

    let names: Vec<String> = files
        .iter()
        .map(|(file, added, removed)| format!("{file} +{added} −{removed}"))
        .collect();

    listed(&names)
}

fn check_label(calls: &[Call]) -> String {
    let names: Vec<String> = calls
        .iter()
        .map(|call| format!("{}: {}", check_command(call).unwrap_or_default(), verdict(call).1))
        .collect();

    listed(&names)
}

/// The lines of a failed OUTPUT the owner looks for (max. `PEEK_LINES`): the ones that name a
/// failure, else its last ones. With the count of all its lines.
pub(super) fn peek(output: &str) -> (Vec<&str>, usize) {
    let lines: Vec<&str> = output.lines().filter(|line| !line.trim().is_empty()).collect();
    let marked: Vec<&str> = lines
        .iter()
        .filter(|line| FAILURE_MARKS.iter().any(|mark| line.contains(mark)) && !line.contains(" 0 failed"))
        .copied()
        .collect();

    let shown = if marked.is_empty() {
        lines[lines.len().saturating_sub(PEEK_LINES)..].to_vec()
    } else {
        marked.into_iter().take(PEEK_LINES).collect()
    };

    (shown, lines.len())
}

/// A check that failed in the thread: its last result (failed, or fixed by a later pass).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Check {
    pub command: String,
    /// `2 of 12 tests failed`, `12 tests passed`.
    pub detail: String,
    pub failed: bool,
    /// The run of its last result (a click on the check opens it).
    pub key: usize,
    /// The item of that run (a click on the check scrolls to it).
    pub item: usize,
    /// The call of its last failure: its run shows the failed lines while folded.
    call: Option<String>,
}

pub(super) struct CheckResult {
    pub(super) command: String,
    pub(super) state: Verdict,
    pub(super) detail: String,
    pub(super) key: usize,
    pub(super) item: usize,
    pub(super) call: String,
}

/// RESULT into the checks of THREAD: a failure enters, a pass after a failure turns the check
/// to fixed. A check that never failed: 0 entry. The result takes the place of every earlier
/// check it covers (the same command, or a narrower one: `cargo test` covers `cargo test chat`).
pub(super) fn record_check(thread: &mut Thread, result: CheckResult) {
    let failed = match result.state {
        Verdict::Pending => return,
        Verdict::Failed => true,
        Verdict::Passed => false,
    };

    let covered: Vec<usize> = (0..thread.checks.len())
        .filter(|&i| covers(&result.command, &thread.checks[i].command))
        .collect();

    let entry = Check {
        command: result.command,
        detail: result.detail,
        failed,
        key: result.key,
        item: result.item,
        call: failed.then_some(result.call),
    };

    let Some(&at) = covered.first() else {
        if failed {
            thread.checks.push(entry);
        }

        return;
    };

    for &i in covered.iter().rev() {
        let old = thread.checks.remove(i);

        // the run of the old failure folds its failed lines: its rows are stale
        if old.call.is_some() {
            thread.touched.set(thread.touched.get().min(old.item));
        }
    }

    thread.checks.insert(at, entry);
}

/// A run of LATER tests all EARLIER tested: each of its words is a word of EARLIER (`cargo test`
/// covers `cargo test --test tidy`; `cargo test chat` covers 0 of `cargo test`).
fn covers(later: &str, earlier: &str) -> bool {
    let words: Vec<&str> = earlier.split_whitespace().collect();

    later.split_whitespace().all(|word| words.contains(&word))
}

/// The failed lines of the folded run of CALLS, MARGIN before each: the last failure of a check
/// (0 rows once a later run of the check passed), then `└ 4 of 80 lines · click: all`.
pub(super) fn peek_rows(thread: &Thread, calls: &[Call], width: usize, margin: &[Span<'static>]) -> Vec<Row> {
    let failure = calls.iter().find_map(|call| match &call.output {
        Some((_, output)) if peeked(thread, call) => Some(output),
        _ => None,
    });
    let Some(output) = failure else {
        return Vec::new();
    };

    let (lines, all) = peek(output);
    let room = width.saturating_sub(margin.iter().map(Span::width).sum());
    let error = Style::default().fg(theme::pal().error());

    let row = |text: String, style: Style| {
        let cut: String = text.replace('\t', "    ").chars().take(room).collect();

        Row::plain(Line::from([margin.to_vec(), vec![Span::styled(cut, style)]].concat()))
    };

    let mut rows: Vec<Row> = lines
        .iter()
        .map(|line| row(line.trim_end().to_string(), error))
        .collect();

    rows.push(row(
        format!(
            "└ {} of {} · click: all",
            lines.len(),
            crate::domain::naming::counted(all, "line")
        ),
        theme::muted(),
    ));

    rows
}

/// CALL is the last failure of a check: its folded run shows the failed lines.
pub(super) fn peeked(thread: &Thread, call: &Call) -> bool {
    thread.checks.iter().any(|check| check.call.as_ref() == Some(&call.id))
}
