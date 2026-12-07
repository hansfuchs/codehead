//! Read-only workers (`>split`, the MCP tool `workers`): a cheap model explores, the agent writes.
//! Each worker is `claude -p` on the side model with only Read, Grep and Glob (read-only by its
//! tool set, not by a prompt), a fixed brief and a JSON schema for its report. codehead checks
//! every citation against the files: the agent reads a checked report, 0 turns on double checks.

use crate::engine::side_jobs::{self, Job, Runner};
use std::fmt::Write as _;
use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};

/// Max. workers per call (they run in parallel).
const MAX_WORKERS: usize = 6;
/// Lines around a cited line where its quote may start (a model's line numbers drift a bit).
const QUOTE_SLACK: usize = 3;
/// Max. chars of 1 rendered report (the agent carries it for the rest of its session).
const REPORT_MAX: usize = 8000;
/// Max. chars of all reports of 1 split together: 6 workers never add 48k chars to every
/// later turn of the agent; each report gets its share.
const REPORTS_MAX: usize = 16_000;

const SYSTEM: &str = "You are a read-only code explorer for a coding agent. Answer the brief's questions from the files, nothing else. \
Rules: 1 answer per place (a 2nd place: a 2nd answer). `at` is `path:line` (path relative to the working directory). \
`quote` is copied exactly from that line on, max. 3 lines. `mark`: verified (you read it) or inferred (you concluded it). \
A question with 0 answer goes to not_found with every pattern and path you searched. 0 advice unless the brief asks. Short claims.";

/// 1 worker's task, as the agent writes it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(crate) struct Brief {
    pub objective: String,
    #[serde(default)]
    pub questions: Vec<String>,
    /// Paths to look in first (files, dirs).
    #[serde(default)]
    pub scope: Vec<String>,
    /// Paths and topics to leave out.
    #[serde(default)]
    pub skip: Vec<String>,
}

/// 1 answer of a report.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(crate) struct Answer {
    pub question: u64,
    pub claim: String,
    pub at: String,
    pub quote: String,
    #[serde(default)]
    pub mark: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(crate) struct NotFound {
    pub question: u64,
    #[serde(default)]
    pub searched: Vec<String>,
}

/// A worker's report as its schema has it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(crate) struct Report {
    #[serde(default)]
    pub answers: Vec<Answer>,
    #[serde(default)]
    pub not_found: Vec<NotFound>,
    #[serde(default)]
    pub files_read: Vec<String>,
}

/// The JSON schema of a report (`claude -p --json-schema`).
pub(crate) fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "answers": {"type": "array", "items": {"type": "object", "properties": {
                "question": {"type": "integer", "description": "question number, 1 = first"},
                "claim": {"type": "string", "description": "the answer, max. 2 sentences"},
                "at": {"type": "string", "description": "1 place: path:line"},
                "quote": {"type": "string", "description": "exact text from that line on, max. 3 lines"},
                "mark": {"type": "string", "enum": ["verified", "inferred"]}
            }, "required": ["question", "claim", "at", "quote", "mark"]}},
            "not_found": {"type": "array", "items": {"type": "object", "properties": {
                "question": {"type": "integer"},
                "searched": {"type": "array", "items": {"type": "string"}, "description": "patterns and paths searched"}
            }, "required": ["question", "searched"]}},
            "files_read": {"type": "array", "items": {"type": "string"}}
        },
        "required": ["answers", "not_found", "files_read"]
    })
}

/// The prompt of BRIEF for its worker.
pub(crate) fn brief_prompt(brief: &Brief) -> String {
    let mut text = format!("Objective: {}\n\nQuestions:\n", brief.objective);

    for (i, question) in brief.questions.iter().enumerate() {
        let _ = writeln!(text, "{}. {question}", i + 1);
    }

    if !brief.scope.is_empty() {
        let _ = writeln!(text, "\nLook first in: {}", brief.scope.join(", "));
    }

    if !brief.skip.is_empty() {
        let _ = writeln!(text, "\nLeave out: {}", brief.skip.join(", "));
    }

    text
}

/// Whether QUOTE (whitespace-insensitive, its 1st line) stands in DIR's file at AT
/// (`path:line`, ± `QUOTE_SLACK` lines). None: AT names 0 file or line.
pub(crate) fn quote_holds(dir: &Path, at: &str, quote: &str) -> Option<bool> {
    let (path, line) = at.trim().rsplit_once(':')?;
    let line: usize = line.trim().parse().ok()?;

    // the agent names the path: a symlink to a hidden file would answer whether a quote holds
    let text = String::from_utf8(crate::infra::agent_files::read_regular(dir, path.trim())?).ok()?;
    let wanted = squash(quote.lines().find(|row| !row.trim().is_empty()).unwrap_or_default());

    if wanted.is_empty() {
        return Some(false);
    }

    let lines: Vec<&str> = text.lines().collect();
    let from = line.saturating_sub(QUOTE_SLACK + 1);
    let to = (line + QUOTE_SLACK).min(lines.len());

    Some(
        lines
            .get(from..to)
            .unwrap_or_default()
            .iter()
            .any(|row| squash(row).contains(&wanted)),
    )
}

fn squash(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// REPORT of worker NUMBER for BRIEF as Markdown, each citation checked in DIR.
pub(crate) fn render(number: usize, brief: &Brief, report: &Report, dir: &Path) -> String {
    let mut text = format!("## Worker {number}: {}\n", brief.objective);
    let (mut good, mut total) = (0, 0);

    for answer in &report.answers {
        let check = match quote_holds(dir, &answer.at, &answer.quote) {
            Some(true) => {
                good += 1;
                "checked"
            }
            Some(false) => "QUOTE NOT FOUND",
            None => "NO SUCH FILE/LINE",
        };

        total += 1;
        let _ = writeln!(
            text,
            "- Q{} `{}` ({}, {check}): {}",
            answer.question,
            answer.at.trim(),
            if answer.mark.is_empty() { "?" } else { &answer.mark },
            answer.claim.trim()
        );
    }

    for missing in &report.not_found {
        let _ = writeln!(
            text,
            "- Q{} not found · searched: {}",
            missing.question,
            missing.searched.join(", ")
        );
    }

    let _ = writeln!(
        text,
        "- citations: {good}/{total} checked by codehead · files read: {}",
        report.files_read.join(", ")
    );

    text.chars().take(REPORT_MAX).collect()
}

/// Run 1 worker for BRIEF in DIR on BY (blocking).
pub(crate) fn run(dir: &Path, brief: &Brief, by: &Runner) -> Result<Report, String> {
    let (schema, prompt) = (schema(), brief_prompt(brief));
    let answer = side_jobs::ask(
        by,
        &side_jobs::Ask {
            dir,
            system: SYSTEM,
            prompt: &prompt,
            schema: Some(&schema),
            tools: true,
        },
    )?;

    serde_json::from_value(answer.data.unwrap_or_default()).map_err(|error| format!("report: {error}"))
}

/// The `workers` tool of THREAD: BRIEFS (JSON array) in parallel in DIR on the `workers` side job; the
/// checked reports. The runner must read files: an `api:` endpoint cannot.
pub(crate) fn run_all(thread: &str, dir: &Path, briefs: &Value) -> Result<String, String> {
    let by = side_jobs::runner_for(Job::Workers, thread)?.ok_or("workers: off (setting workers)")?;

    if !by.has_tools() {
        return Err(format!(
            "workers: {} reads 0 files: set workers = <harness>[:<model>]",
            by.label()
        ));
    }

    let briefs: Vec<Brief> = serde_json::from_value(briefs.clone()).map_err(|error| format!("briefs: {error}"))?;

    if briefs.is_empty() || briefs.len() > MAX_WORKERS {
        return Err(format!("briefs: 1 to {MAX_WORKERS}"));
    }

    let reports: Vec<Result<Report, String>> = std::thread::scope(|scope| {
        let runs: Vec<_> = briefs
            .iter()
            .map(|brief| scope.spawn(|| run(dir, brief, &by)))
            .collect();

        runs.into_iter()
            .map(|run| run.join().unwrap_or_else(|_| Err("worker crashed".into())))
            .collect()
    });

    let share = (REPORTS_MAX / briefs.len().max(1)).min(REPORT_MAX);
    let parts: Vec<String> = briefs
        .iter()
        .zip(reports)
        .enumerate()
        .map(|(i, (brief, report))| match report {
            Ok(report) => render(i + 1, brief, &report, dir).chars().take(share).collect(),
            Err(error) => format!("## Worker {}: {}\n- failed: {error}\n", i + 1, brief.objective),
        })
        .collect();

    Ok(parts.join("\n"))
}

/// TASK of a `>split TASK` message (None: another message).
pub(crate) fn split_task(text: &str) -> Option<String> {
    let rest = text.trim_start().strip_prefix(">split")?;

    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }

    Some(rest.trim().to_string())
}

/// The message `>split TASK` sends: plan read-only workers, run them, then do the writing alone.
pub(crate) fn split_prompt(task: &str) -> String {
    format!(
        "[codehead split] Task: {task}\n\n\
1. Split the reading this task needs into 1-{MAX_WORKERS} read-only workers. 1 worker per independent question set; 0 worker for what you already know or for fewer than ~10 files of reading.\n\
2. Show the split: 1 line per worker (objective, scope).\n\
3. Call the codehead tool `workers` once with all briefs (they run in parallel on a cheap model, read-only). Each brief: objective, numbered questions, scope (paths, line ranges), skip.\n\
4. Trust lines marked `checked`: codehead verified the quote at that place. Re-read only lines marked `QUOTE NOT FOUND` or `NO SUCH FILE/LINE`.\n\
5. You alone write the code: 0 worker edits."
    )
}

#[cfg(test)]
#[path = "workers_tests.rs"]
mod tests;
