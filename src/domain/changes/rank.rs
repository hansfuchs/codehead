//! Review order and review levels of the changes view by a side job (setting `classify`, unset:
//! the 1st installed harness, its cheapest model; `engine::side_jobs`): files in groups that
//! do 1 thing, groups in reading order (schema / API → logic → glue → UI → docs → tests →
//! generated), a title + why per group, a why and a level (critical · high · medium · low) per
//! file. 1 call per set of changed paths (`<thread dir>/rank.json`), 0 tools, structured output.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::domain::changes::{Cat, FileDiff, Kind};
use crate::engine::side_jobs::{self, Ask, Job, Runner};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct RFile {
    pub path: String,
    pub why: String,
    /// critical, high, medium or low ("": an older rank, path rules decide).
    #[serde(default)]
    pub level: String,
}

/// How much a file's change needs a review: the tabs of the changes view. A comment's severity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Level {
    Critical,
    High,
    #[default]
    Medium,
    Low,
}

impl Level {
    pub(crate) const ALL: [Level; 4] = [Level::Critical, Level::High, Level::Medium, Level::Low];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Level::Critical => "critical",
            Level::High => "high",
            Level::Medium => "medium",
            Level::Low => "low",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Level> {
        let trimmed = text.trim();

        // the reviewer's words too: major, minor
        match trimmed.to_ascii_lowercase().as_str() {
            "major" => Some(Level::High),
            "minor" => Some(Level::Low),
            _ => Level::ALL
                .into_iter()
                .find(|level| level.label().eq_ignore_ascii_case(trimmed)),
        }
    }

    /// DELTA steps through ALL, wrapping (the comment modal's ←→).
    pub(crate) fn step(self, delta: isize) -> Level {
        let i = Level::ALL.iter().position(|level| *level == self).unwrap_or(2) as isize;

        Level::ALL[(i + delta).rem_euclid(Level::ALL.len() as isize) as usize]
    }
}

/// Files that run as the owner later, outside any sandbox: harness hooks and MCP servers,
/// direnv, CI, git hooks, build scripts. Critical whatever a ranking says (an agent that writes
/// one gets code run by the owner's next session, `cd`, CI or build).
const RUNS_LATER: [&str; 10] = [
    ".claude/",
    ".mcp.json",
    ".envrc",
    ".github/workflows/",
    ".husky/",
    ".githooks/",
    ".vscode/tasks.json",
    "build.rs",
    ".codehead/",
    ".helix/",
];

/// PATH runs as the owner later (`RUNS_LATER`).
pub(crate) fn runs_later(path: &str) -> bool {
    let lowered = path.to_ascii_lowercase();

    RUNS_LATER
        .iter()
        .any(|part| lowered.starts_with(part) || lowered.contains(&format!("/{part}")))
}

/// The level of F by path rules (before or without the agent's call).
pub(crate) fn guess(file: &FileDiff) -> Level {
    if runs_later(&file.path) {
        return Level::Critical;
    }

    let lowered = file.path.to_ascii_lowercase();
    let risky = [
        "auth",
        "security",
        "crypto",
        "password",
        "secret",
        "token",
        "permission",
        "acl",
        "payment",
        "billing",
        "migration",
        "sandbox",
        "guard",
        "session",
    ];

    match file.cat {
        Cat::Docs | Cat::Tests | Cat::Generated => Level::Low,
        _ if file.binary => Level::Low,
        _ if risky.iter().any(|word| lowered.contains(word)) => Level::Critical,
        Cat::Schema => Level::High,
        Cat::Logic if file.add + file.del >= 30 => Level::High,
        _ => Level::Medium,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Group {
    pub title: String,
    pub why: String,
    pub files: Vec<RFile>,
    /// The group can change speed, memory or size of a hot path: codehead runs the benches.
    #[serde(default)]
    pub perf: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Rank {
    /// Hash of the set of paths it ranked.
    pub key: u64,
    pub model: String,
    pub groups: Vec<Group>,
}

/// Diff lines in the prompt, all files together.
const BUDGET: usize = 600;
/// Files above this: 0 call (path rules only).
const MAX_FILES: usize = 400;

/// Key of FILES: the set of their paths (content edits keep a rank, a new or gone file renews it).
pub(crate) fn key(files: &[FileDiff]) -> u64 {
    let paths: BTreeSet<&str> = files.iter().map(|file| file.path.as_str()).collect();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();

    paths.hash(&mut hasher);
    hasher.finish()
}

fn path(id: &str) -> PathBuf {
    crate::engine::store::thread_dir(id).join("rank.json")
}

pub(crate) fn cached(id: &str) -> Option<Rank> {
    // host file: the thread dir, 0 agent writes there
    std::fs::read(path(id))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
}

fn store(id: &str, rank: &Rank) {
    if let Ok(bytes) = serde_json::to_vec_pretty(rank) {
        let _ = crate::engine::write_atomic(&path(id), &bytes);
    }
}

/// The prompt for FILES: each file's path, category guess, size, and its diff cut to a share
/// of BUDGET lines.
pub(crate) fn prompt(files: &[FileDiff]) -> String {
    let per = (BUDGET / files.len().max(1)).clamp(8, 60);
    let mut text = String::from(
        "Order these changed files for a code review: the reviewer reads top to bottom.\n\
- Group files that do 1 thing together.\n\
- Groups in reading order: data model, schema, API contracts first; then business logic; then glue (handlers, wiring, config); then UI; then docs; then tests; generated files and lockfiles last.\n\
- Group: title (max. 6 words), why (1 sentence, max. 15 words: what it changes and why it matters).\n\
- Group perf: true only when it can change the speed, memory or size of a hot path (parsing, rendering, queries, loops over data, allocation, caching, build output); false for docs, tests, config, UI text, plain wiring.\n\
- File: why (max. 12 words: what the change in it does) and level: critical (security, auth, money, data loss, important business logic, other changes that must not break), high (likely needs a careful review), medium (worth a look), low (docs, tests, trivial or generated).\n\
- Use every path below exactly once, spelled as given. 0 notes, 0 text outside the result.\n\n",
    );

    for file in files {
        let _ = writeln!(
            text,
            "## {} ({}, +{} −{})",
            file.path,
            file.cat.label(),
            file.add,
            file.del
        );

        append_file_hunks(per, file, &mut text);

        if file.binary {
            text.push_str("(binary)\n");
        }

        text.push('\n');
    }

    text
}

fn append_hunk_lines(per: usize, text: &mut String, shown: &mut usize, hunk: &super::Hunk) -> bool {
    for line in hunk.lines.iter().filter(|line| line.kind != Kind::Ctx) {
        if *shown == per {
            text.push_str("…\n");
            return true;
        }

        text.push(if line.kind == Kind::Add { '+' } else { '-' });
        text.push_str(&line.text.chars().take(160).collect::<String>());
        text.push('\n');
        *shown += 1;
    }

    false
}

fn append_hunk_context(text: &mut String, hunk: &super::Hunk) {
    if !hunk.ctx.is_empty() {
        let _ = writeln!(text, "@@ {}", hunk.ctx);
    }
}

/// The result's schema (strict: Codex wants every property required, 0 extra ones).
fn schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {"groups": {"type": "array", "items": {"type": "object", "additionalProperties": false, "properties": {
            "title": {"type": "string"}, "why": {"type": "string"}, "perf": {"type": "boolean"},
            "files": {"type": "array", "items": {"type": "object", "additionalProperties": false, "properties": {
                "path": {"type": "string"}, "why": {"type": "string"},
                "level": {"type": "string", "enum": ["critical", "high", "medium", "low"]}}, "required": ["path", "why", "level"]}}},
            "required": ["title", "why", "perf", "files"]}}},
        "required": ["groups"]
    })
}

/// 1st line of S, trimmed (a model note after a newline goes).
fn line1(text: &str) -> String {
    text.lines().next().unwrap_or_default().trim().to_string()
}

/// The classifier of thread ID (setting `classify`, `side_jobs::runner_for`). None: `off` or 0
/// runner (path rules).
pub(crate) fn runner(id: &str) -> Option<Runner> {
    side_jobs::runner_for(Job::Classify, id).ok().flatten()
}

/// Groups of the structured answer DATA, only paths of FILES, each once.
pub(crate) fn parse(data: &Value, files: &[FileDiff]) -> Result<Vec<Group>, String> {
    let mut seen = BTreeSet::new();
    let groups: Vec<Group> = data["groups"]
        .as_array()
        .ok_or("rank: 0 groups")?
        .iter()
        .map(|group| Group {
            title: line1(group["title"].as_str().unwrap_or_default()),
            why: line1(group["why"].as_str().unwrap_or_default()),
            perf: group["perf"].as_bool().unwrap_or_default(),
            files: group["files"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|file| {
                    let path = file["path"].as_str()?.trim();

                    let level = if runs_later(path) {
                        Level::Critical.label().to_string()
                    } else {
                        Level::parse(file["level"].as_str().unwrap_or_default())
                            .map_or_default(|level| level.label().to_string())
                    };

                    (files.iter().any(|known| known.path == path) && seen.insert(path.to_string())).then(|| RFile {
                        path: path.to_string(),
                        why: line1(file["why"].as_str().unwrap_or_default()),
                        level,
                    })
                })
                .collect(),
        })
        .filter(|group| !group.files.is_empty())
        .collect();

    if groups.is_empty() {
        Err("rank: 0 known paths".into())
    } else {
        Ok(groups)
    }
}

const SYSTEM: &str =
    "You order and classify code changes for a human review. Output only the structured result: 0 notes, 0 extra text.";

/// Rank and classify FILES of DIR with BY (blocking: run it on a thread). Stores the result for ID.
pub(crate) fn run(id: &str, dir: &Path, files: &[FileDiff], by: &Runner) -> Result<Rank, String> {
    if files.len() > MAX_FILES {
        return Err(format!("classify: {} files, max. {MAX_FILES}", files.len()));
    }

    let schema = schema();
    let prompt = prompt(files);
    let answer = side_jobs::ask(
        by,
        &Ask {
            dir,
            system: SYSTEM,
            prompt: &prompt,
            schema: Some(&schema),
            tools: false,
        },
    )
    .map_err(|error| format!("classify: {error}"))?;
    let data = answer.data.unwrap_or_default();
    let mut groups = parse(&data, files)?;

    raise_by_fixes(&mut groups, &fix_counts(dir));
    let rank = Rank {
        key: key(files),
        model: by.label(),
        groups,
    };

    store(id, &rank);

    Ok(rank)
}

/// Fix commits a file needs in `FIX_WINDOW` for its level to go 1 step up.
const FIXES_RAISE: usize = 3;
const FIX_WINDOW: &str = "--since=180.days";

/// Per path of DIR: the commits of `FIX_WINDOW` whose subject starts with `fix` (git history:
/// a file fixed often breaks often, whatever the model read in the diff).
pub(crate) fn fix_counts(dir: &Path) -> std::collections::HashMap<String, usize> {
    let log = crate::infra::git::stdout(
        dir,
        &["log", FIX_WINDOW, "--no-merges", "--name-only", "--format=%x00%s"],
    )
    .unwrap_or_default();
    let mut counts = std::collections::HashMap::new();

    for commit in log.split('\0').filter(|commit| !commit.trim().is_empty()) {
        let mut lines = commit.lines();
        let fix = lines
            .next()
            .is_some_and(|subject| subject.trim_start().to_ascii_lowercase().starts_with("fix"));

        for path in lines.filter(|line| fix && !line.trim().is_empty()) {
            *counts.entry(path.trim().to_string()).or_insert(0) += 1;
        }
    }

    counts
}

/// A file of GROUPS fixed `FIXES_RAISE` times or more (FIXES): its level 1 step up (low and
/// medium only), its why names the fixes.
pub(crate) fn raise_by_fixes(groups: &mut [Group], fixes: &std::collections::HashMap<String, usize>) {
    for file in groups.iter_mut().flat_map(|group| group.files.iter_mut()) {
        let count = fixes.get(&file.path).copied().unwrap_or_default();
        let level = Level::parse(&file.level).unwrap_or_default();
        if count < FIXES_RAISE || level <= Level::High {
            continue;
        }

        file.level = level.step(-1).label().to_string();
        let _ = write!(file.why, " · {count} fixes in 180 days");
    }
}

#[cfg(test)]
#[path = "rank_tests.rs"]
mod tests;

fn append_file_hunks(per: usize, file: &FileDiff, text: &mut String) {
    let mut shown = 0;

    'hunks: for hunk in &file.hunks {
        append_hunk_context(text, hunk);

        if append_hunk_lines(per, text, &mut shown, hunk) {
            break 'hunks;
        }
    }
}
