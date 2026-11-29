//! Findings of a reviewer on the changes view's diff (setting `review`, a side job: unset, the
//! default agent's harness on its cheapest model; `off`: 0 reviews): 1 call with read-only tools
//! in the worktree where the runner has tools, structured output. Kept in
//! `<thread dir>/findings.json`.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::engine::side_jobs::{self, Ask, Runner};
use crate::features::changes::{FileDiff, Kind};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Finding {
    pub file: String,
    /// New-side line.
    pub line: u32,
    /// critical, major or minor.
    pub severity: String,
    pub title: String,
    pub body: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Review {
    pub model: String,
    pub findings: Vec<Finding>,
}

/// Diff lines in the prompt, all files together.
const BUDGET: usize = 3000;

fn path(id: &str) -> PathBuf {
    crate::engine::store::thread_dir(id).join("findings.json")
}

pub(crate) fn cached(id: &str) -> Option<Review> {
    std::fs::read(path(id))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
}

pub(crate) fn store(id: &str, review: &Review) {
    if let Ok(bytes) = serde_json::to_vec_pretty(review) {
        let _ = crate::engine::write_atomic(&path(id), &bytes);
    }
}

pub(crate) fn prompt(files: &[FileDiff]) -> String {
    let mut prompt = ReviewPrompt {
        text: INTRO.to_string(),
        count: 0,
    };

    for file in files.iter().filter(|file| !file.binary) {
        if !prompt.file(file) {
            break;
        }
    }

    prompt.text
}

fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {"findings": {"type": "array", "items": {"type": "object", "properties": {
            "file": {"type": "string"}, "line": {"type": "integer"},
            "severity": {"type": "string", "enum": ["critical", "major", "minor"]},
            "title": {"type": "string"}, "body": {"type": "string"}},
            "required": ["file", "line", "severity", "title", "body"]}}},
        "required": ["findings"]
    })
}

/// Findings of the structured answer DATA: only files of FILES, critical first.
pub(crate) fn parse(data: &Value, files: &[FileDiff]) -> Result<Vec<Finding>, String> {
    let one = |field: &Value| {
        field
            .as_str()
            .unwrap_or_default()
            .lines()
            .next()
            .unwrap_or_default()
            .trim()
            .to_string()
    };

    let mut out: Vec<Finding> = data["findings"]
        .as_array()
        .ok_or("review: 0 findings list")?
        .iter()
        .filter_map(|item| {
            let file = item["file"].as_str()?.trim().to_string();

            files.iter().any(|diff| diff.path == file).then(|| Finding {
                file,
                line: item["line"].as_u64().unwrap_or(1).max(1) as u32,
                severity: one(&item["severity"]),
                title: one(&item["title"]),
                body: item["body"].as_str().unwrap_or_default().trim().to_string(),
            })
        })
        .collect();

    let rank = |severity: &str| match severity {
        "critical" => 0,
        "major" => 1,
        _ => 2,
    };

    out.sort_by_key(|finding| rank(&finding.severity));

    Ok(out)
}

/// Review FILES of DIR with BY (blocking: run it on a thread). Stores the result for ID.
pub(crate) fn run(id: &str, dir: &Path, files: &[FileDiff], by: &Runner) -> Result<Review, String> {
    // the checks' findings first: the model judges what a linter cannot
    let prompt = format!("{}{}", crate::engine::checks::review_section(id), prompt(files));
    let schema = schema();
    let answer = side_jobs::ask(
        by,
        &Ask {
            dir,
            system: "You review code changes for real defects. Read-only: you change 0 files. Output only the structured result: 0 notes, 0 extra text.",
            prompt: &prompt,
            schema: Some(&schema),
            tools: true,
        },
    )
    .map_err(|error| format!("review: {error}"))?;
    let findings = parse(&answer.data.unwrap_or_default(), files)?;
    let review = Review {
        model: by.label(),
        findings,
    };

    store(id, &review);

    Ok(review)
}

/// The comment text of finding FINDING (for the batch to an agent).
pub(crate) fn as_comment(finding: &Finding) -> String {
    format!("[{}] {}: {}", finding.severity, finding.title, finding.body)
}

const INTRO: &str = "Review this change set as a senior engineer. Find real problems only: bugs, wrong logic, missing error handling, security issues, races, broken edge cases, API misuse, data loss. Skip style, naming and formatting.\n\
- Per finding: file (the path as given), line (its new-side line number, as in the `N|` prefix), severity (critical, major or minor), title (max. 10 words), body (max. 2 sentences: what breaks, how to fix).\n\
- Read files of the worktree when the diff alone leaves a doubt. 0 findings is a valid answer.\n\n";

struct ReviewPrompt {
    text: String,
    count: usize,
}

impl ReviewPrompt {
    fn file(&mut self, file: &FileDiff) -> bool {
        let _ = writeln!(self.text, "## {}", file.path);
        let complete = file.hunks.iter().all(|hunk| self.hunk(hunk));

        if !complete {
            return false;
        }

        self.text.push('\n');
        true
    }

    fn hunk(&mut self, hunk: &crate::domain::changes::Hunk) -> bool {
        let _ = writeln!(self.text, "@@ {}", hunk.ctx);

        hunk.lines.iter().all(|line| self.line(line))
    }

    fn line(&mut self, line: &crate::domain::changes::DLine) -> bool {
        if self.count == BUDGET {
            self.text.push_str("… (diff cut)\n");
            return false;
        }

        let (sign, number) = match line.kind {
            Kind::Add => ('+', line.new),
            Kind::Del => ('-', None),
            Kind::Ctx => (' ', line.new),
        };

        let number = number.map_or("    ".to_string(), |number| format!("{number:>4}"));
        let _ = writeln!(self.text, "{number}|{sign}{}", line.text);

        self.count += 1;

        true
    }
}

#[cfg(test)]
#[path = "changes_review_tests.rs"]
mod tests;
