//! What a tool call is for the owner: the kind of work, what it belongs with, how it ended.
//! Facts come from git and exit codes (`store::Effect`); text of an output proves no success.

use serde_json::Value;

pub(crate) mod causes;
pub(crate) mod ci;
pub(crate) mod command;
pub(crate) mod ended;
pub(crate) mod letter;
pub(crate) mod page;

use command::{Program, base, programs};

/// The kind of work of 1 row in the chat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Sort {
    Edited,
    Checked,
    Tried,
    Looked,
    /// Looked for something on the web.
    Web,
    Committed,
    /// Git brought files into the worktree.
    Took,
    Published,
    Ci,
    Delegated,
    Ran,
    /// Bookkeeping of the agent: 0 rows.
    Hidden,
}

/// SORT, and what calls of 1 row share.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Class {
    pub sort: Sort,
    pub same: String,
}

const LOOKS: [&str; 5] = ["Read", "Grep", "Glob", "LS", "NotebookRead"];
const EDITS: [&str; 4] = ["Edit", "Write", "MultiEdit", "NotebookEdit"];
const BOOKKEEPING: [&str; 14] = [
    "TodoWrite",
    "TodoRead",
    "ToolSearch",
    "TaskCreate",
    "TaskUpdate",
    "TaskList",
    "TaskGet",
    "TaskOutput",
    "BashOutput",
    "ScheduleWakeup",
    "AskUserQuestion",
    "ExitPlanMode",
    "EnterPlanMode",
    "ReportFindings",
];
/// Programs that look for something.
const SEARCHES: [&str; 7] = ["rg", "grep", "egrep", "ag", "ack", "find", "fd"];
/// Programs that show a part of what they read.
const FILTERS: [&str; 6] = ["sed", "awk", "jq", "yq", "diff", "cmp"];
const GIT_LOOKS: [&str; 12] = [
    "log",
    "show",
    "diff",
    "status",
    "blame",
    "branch",
    "ls-files",
    "rev-parse",
    "grep",
    "remote",
    "worktree",
    "stash",
];
/// Programs that run a script of their language.
const INTERPRETERS: [&str; 10] = [
    "python", "python3", "node", "deno", "ruby", "perl", "bash", "sh", "zsh", "tsx",
];
/// Runners that check on their own: `pytest`, `npx tsc`.
const CHECKERS: [&str; 14] = [
    "pytest",
    "jest",
    "vitest",
    "tsc",
    "eslint",
    "ruff",
    "mypy",
    "rspec",
    "phpunit",
    "nextest",
    "biome",
    "tidy",
    "shellcheck",
    "stylelint",
];
/// Tools that check with one of `TASKS`: `cargo test`, `pnpm run lint`.
const TOOLS: [&str; 10] = [
    "cargo", "just", "make", "npm", "pnpm", "yarn", "bun", "go", "deno", "npx",
];
const TASKS: [&str; 10] = [
    "test",
    "check",
    "clippy",
    "build",
    "lint",
    "vet",
    "perf",
    "typecheck",
    "nextest",
    "tidy",
];
/// Words of a command up to its task (`uv run python -m pytest`).
const HEAD: usize = 5;

/// What call NAME with INPUT is. A call whose files changed goes to the edited row later.
pub(crate) fn class(name: &str, input: &Value) -> Class {
    let of = |sort: Sort| Class {
        sort,
        same: String::new(),
    };
    let text = |key: &str| input[key].as_str().unwrap_or_default();

    match name {
        "Bash" | "shell" | "exec_command" => shell(text("command")),
        "WebSearch" | "WebFetch" => of(Sort::Web),
        "Task" | "Agent" => Class {
            sort: Sort::Delegated,
            same: format!("{}{}", text("description"), text("prompt")),
        },
        _ if LOOKS.contains(&name) => of(Sort::Looked),
        _ if EDITS.contains(&name) && is_scratch(text("file_path")) => Class {
            sort: Sort::Tried,
            same: text("file_path").to_string(),
        },
        _ if EDITS.contains(&name) => of(Sort::Edited),
        _ if BOOKKEEPING.contains(&name) || name.starts_with("mcp__codehead__") => of(Sort::Hidden),
        _ if publishes(name) => Class {
            sort: Sort::Published,
            same: format!(
                "{}{}",
                text("slug"),
                if text("slug").is_empty() { text("title") } else { "" }
            ),
        },
        _ if name.starts_with("mcp__") && name.contains("artifact") => of(Sort::Hidden),
        _ => of(Sort::Ran),
    }
}

fn publishes(name: &str) -> bool {
    name == "Artifact"
        || name.contains("artifact")
            && ["publish_files", "publish_version", "edit_version"]
                .iter()
                .any(|tool| name.ends_with(tool))
}

fn shell(command: &str) -> Class {
    let programs = programs(command);
    let of = |sort: Sort, same: String| Class { sort, same };

    if programs.iter().any(|program| program.git() == "commit") {
        return of(Sort::Committed, command.to_string());
    }

    let checks = checks(command);

    if !checks.is_empty() {
        let lines: Vec<String> = checks.iter().map(Program::line).collect();

        return of(Sort::Checked, format!("{}\n{}", folder(command), lines.join("\n")));
    }

    if let Some(program) = programs.iter().find(|program| is_ci(program)) {
        return of(Sort::Ci, program.arguments().nth(2).unwrap_or_default().to_string());
    }

    if command::takes(command) {
        return of(Sort::Took, command.to_string());
    }

    if let Some(script) = script(command) {
        return of(Sort::Tried, script);
    }

    if !programs.is_empty() && programs.iter().all(looks) {
        return of(Sort::Looked, String::new());
    }

    of(Sort::Ran, String::new())
}

/// The checks COMMAND runs, in order.
pub(crate) fn checks(command: &str) -> Vec<Program> {
    programs(command).into_iter().filter(checks_something).collect()
}

/// `cargo test`, `pnpm run lint`, `npx tsc`, `cargo fmt --check`.
pub(crate) fn checks_something(program: &Program) -> bool {
    if program.name() == "cargo" && program.task() == "fmt" {
        return program.has("--check");
    }

    let head = &program.words[..program.words.len().min(HEAD)];
    let alone = head.iter().any(|word| CHECKERS.contains(&base(word)));

    let is_task = |word: &String| {
        TASKS
            .iter()
            .any(|task| word == task || word.strip_prefix(task).is_some_and(|rest| rest.starts_with(':')))
    };

    alone && !program.formats() && !program.has("install")
        || TOOLS.contains(&program.name()) && head.iter().skip(1).any(is_task)
}

fn is_ci(program: &Program) -> bool {
    program.name() == "gh"
        && matches!(program.task(), "pr" | "run")
        && matches!(
            program.arguments().nth(1),
            Some("checks" | "watch" | "create" | "view" | "merge")
        )
}

fn looks(program: &Program) -> bool {
    let name = program.name();
    let writes =
        program.has("-i") || program.words.iter().any(|word| word.starts_with("-i.")) || program.has("-delete");

    command::READERS.contains(&name)
        || SEARCHES.contains(&name) && !writes && !program.has("-exec")
        || FILTERS.contains(&name) && !writes
        || GIT_LOOKS.contains(&program.git())
        || name == "gh" && matches!(program.arguments().nth(1), Some("view" | "list" | "status" | "diff"))
}

/// The script COMMAND hands over as text, with its interpreter.
pub(crate) fn handed(command: &str) -> Option<(String, String)> {
    command::heredoc(command).filter(|(program, _)| INTERPRETERS.contains(&program.as_str()))
}

/// The script COMMAND tries: the text it hands over, or its file outside the checkout.
fn script(command: &str) -> Option<String> {
    if let Some((_, text)) = handed(command) {
        return Some(text);
    }

    let folder = folder(command);

    programs(command).iter().find_map(|program| {
        let runs = INTERPRETERS.contains(&program.name());
        let inline = program
            .words
            .iter()
            .position(|word| matches!(word.as_str(), "-c" | "-e" | "-lc"));
        if let Some(at) = inline.filter(|_| runs) {
            return program.words.get(at + 1).cloned();
        }

        let file = if runs {
            program.task()
        } else {
            program.words[0].as_str()
        };
        if runs && is_scratch(&folder) && !file.is_empty() && !file.starts_with('/') {
            return Some(format!("{}/{file}", folder.trim_end_matches('/')));
        }

        is_scratch(file).then(|| file.to_string())
    })
}

/// PATH is a throwaway file: in a temp folder.
// temp dir: compared with what an agent typed, 0 files are written
pub(crate) fn is_scratch(path: &str) -> bool {
    ["/tmp/", "/var/tmp/", "$TMPDIR", "${TMPDIR", "$S/", "$SCRATCH"]
        .iter()
        .any(|start| path.starts_with(start))
        || path.contains("/scratchpad/")
}

/// The folder COMMAND goes to first, empty: it stays.
pub(crate) fn folder(command: &str) -> String {
    let line = command.trim_start();

    line.strip_prefix("cd ")
        .and_then(|rest| rest.split(['&', ';', '\n']).next())
        .map_or_default(|dir| dir.trim().trim_matches(['"', '\'']).to_string())
}

/// The check of PROGRAM in 1 word: `tests`, `clippy`, `types`, `format`; else its first words.
pub(crate) fn check_name(program: &Program) -> String {
    let has = |word: &str| program.words.iter().any(|other| base(other) == word);
    if has("clippy") {
        return "clippy".into();
    }

    if program.name() == "just" || program.name() == "make" || has("tidy") && !has("test") {
        return first_words(program, 2);
    }

    let names = [
        (
            ["test", "pytest", "jest", "vitest", "nextest", "rspec", "phpunit"].as_slice(),
            "tests",
        ),
        (&["tsc", "typecheck", "mypy"], "types"),
        (&["eslint", "lint", "ruff", "biome", "stylelint", "shellcheck"], "lint"),
        (&["fmt", "prettier"], "format"),
        (&["build"], "build"),
    ];

    names
        .iter()
        .find(|(words, _)| words.iter().any(|word| has(word)))
        .map_or_else(|| first_words(program, 2), |(_, name)| (*name).to_string())
}

/// The program and the WORDS after it that are no options.
pub(crate) fn first_words(program: &Program, count: usize) -> String {
    std::iter::once(program.name())
        .chain(program.arguments().filter(|word| !word.contains('/')))
        .take(count)
        .collect::<Vec<_>>()
        .join(" ")
}

/// A search with its words: `fn open_runs` of `rg -n "fn open_runs" src`.
pub(crate) fn search_of(program: &Program) -> Option<String> {
    let name = program.name();
    if !SEARCHES.contains(&name) && program.git() != "grep" {
        return None;
    }

    if matches!(name, "find" | "fd") {
        let after = |flag: &str| {
            let at = program.words.iter().position(|word| word == flag)?;

            program.words.get(at + 1).cloned()
        };

        return after("-name")
            .or_else(|| after("-iname"))
            .or_else(|| (name == "fd").then(|| program.task().to_string()));
    }

    let skip = usize::from(program.git() == "grep");

    program.arguments().nth(skip).map(String::from)
}

/// The files a reader shows, with the lines of `sed -n 10,40p`.
pub(crate) fn reads_of(program: &Program) -> Vec<(String, String)> {
    let readers = ["cat", "head", "tail", "bat", "less", "sed", "nl", "wc"];
    if !readers.contains(&program.name()) {
        return Vec::new();
    }

    let mut lines = String::new();
    let mut files = Vec::new();

    for word in program.arguments() {
        let range = word.strip_suffix('p').filter(|range| {
            range.contains(',')
                && range
                    .chars()
                    .all(|letter| letter.is_ascii_digit() || matches!(letter, ',' | '$'))
        });

        match range {
            Some(range) => lines = range.replacen(',', " to ", 1),
            None if word.contains(['.', '/']) && !word.contains([' ', '{', ';']) => files.push(word.to_string()),
            None => {}
        }
    }

    files.into_iter().map(|file| (file, lines.clone())).collect()
}

#[cfg(test)]
#[path = "outcome_tests.rs"]
mod tests;
