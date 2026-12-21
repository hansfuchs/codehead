//! The programs a shell command starts: 0 `cd`, 0 environment, 0 heredoc text.

use crate::domain::shell_words::{Token, tokens};

/// A simple command: its words, the program first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Program {
    pub words: Vec<String>,
}

/// Words the shell itself takes, or that only set the scene for what comes after.
const SCENERY: [&str; 25] = [
    "cd", "export", "set", "source", ".", "pushd", "popd", "true", "false", "then", "else", "elif", "fi", "do", "done",
    "for", "while", "until", "case", "esac", "unset", "local", "trap", "wait", "sleep",
];
/// Programs that start the one after them.
const WRAPPERS: [&str; 10] = [
    "sudo", "time", "nice", "nohup", "exec", "command", "env", "timeout", "stdbuf", "xvfb-run",
];
/// Git commands that bring files into the worktree: git's change, not the agent's.
const TAKES: [&str; 11] = [
    "checkout",
    "switch",
    "restore",
    "stash",
    "merge",
    "pull",
    "rebase",
    "reset",
    "cherry-pick",
    "revert",
    "am",
];

impl Program {
    /// The name of the program without its folder.
    pub(crate) fn name(&self) -> &str {
        base(&self.words[0])
    }

    /// The first word after the program that is no option.
    pub(crate) fn task(&self) -> &str {
        self.arguments().next().unwrap_or_default()
    }

    /// The words after the program, 0 options.
    pub(crate) fn arguments(&self) -> impl Iterator<Item = &str> {
        self.words[1..]
            .iter()
            .map(String::as_str)
            .filter(|word| !word.starts_with(['-', '+']))
    }

    pub(crate) fn has(&self, word: &str) -> bool {
        self.words.iter().any(|other| other == word)
    }

    pub(crate) fn line(&self) -> String {
        self.words.join(" ")
    }

    /// The git command (`commit` of `git -C dir commit`), empty: 0 git.
    pub(crate) fn git(&self) -> &str {
        if self.name() != "git" {
            return "";
        }

        let is_flag = |at: &usize| self.words[*at].starts_with('-');
        let takes_next = |at: usize| matches!(self.words[at].as_str(), "-C" | "-c");

        (1..self.words.len())
            .find(|at| !is_flag(at) && !takes_next(at - 1))
            .map_or("", |at| &self.words[at])
    }

    /// It only rewrites spaces and line breaks, or fixes lint on its own.
    pub(crate) fn formats(&self) -> bool {
        let writes = self.has("--write") || self.has("--fix") || self.has("-w") || self.has("--apply");

        match self.name() {
            "cargo" => self.task() == "fmt" && !self.has("--check"),
            "go" => self.task() == "fmt",
            "rustfmt" | "black" | "isort" | "shfmt" | "stylua" => !self.has("--check"),
            "ruff" => self.task() == "format" && !self.has("--check"),
            "prettier" | "gofmt" | "eslint" | "biome" => writes,
            "npx" | "pnpm" | "bunx" | "yarn" => {
                writes && ["prettier", "eslint", "biome"].iter().any(|tool| self.has(tool))
            }
            _ => false,
        }
    }
}

pub(crate) fn base(path: &str) -> &str {
    path.trim_end_matches('/').rsplit('/').next().unwrap_or_default()
}

/// The programs COMMAND starts, in order.
pub(crate) fn programs(command: &str) -> Vec<Program> {
    let mut found = Vec::new();
    let mut words: Vec<String> = Vec::new();
    let mut redirected = false;

    for token in tokens(&without_sums(&without_heredocs(command))) {
        match token {
            Token::Separator => found.extend(program(std::mem::take(&mut words))),
            Token::Redirect(_) => redirected = true,
            Token::Word(_) if std::mem::take(&mut redirected) => {}
            Token::Word(word) => words.push(word),
        }
    }

    found.extend(program(words));

    found
}

/// WORDS from their program on. None: only scenery.
fn program(words: Vec<String>) -> Option<Program> {
    let assigns = |word: &String| word.contains('=') && !word.starts_with(['-', '=']);
    let mut rest = words.into_iter().skip_while(move |word| assigns(word)).peekable();

    while let Some(word) = rest.peek() {
        let word = base(word).to_string();
        if SCENERY.contains(&word.as_str()) && !matches!(word.as_str(), "then" | "do" | "else") {
            return None;
        }

        let wraps = WRAPPERS.contains(&word.as_str());
        if !wraps && !matches!(word.as_str(), "then" | "do" | "else" | "{" | "!" | "if") {
            break;
        }

        rest.next();

        while wraps && rest.next_if(|next| is_wrapper_argument(next)).is_some() {}
    }

    let words: Vec<String> = rest.collect();

    (!words.is_empty() && words[0] != "}").then_some(Program { words })
}

/// `-k`, `580`, `5m`, `NAME=value` between a wrapper and its program.
fn is_wrapper_argument(word: &str) -> bool {
    word.starts_with(['-', '+']) || word.contains('=') || word.starts_with(|first: char| first.is_ascii_digit())
}

/// COMMAND without the text of its heredocs (`<<'E' … E`): data, or a script of another language.
fn without_heredocs(command: &str) -> String {
    let mut kept: Vec<&str> = Vec::new();
    let mut lines = command.lines();

    while let Some(line) = lines.next() {
        kept.push(line);

        // a `<<` in quotes or a sum has no end line: the lines after it stay
        let mut ahead = lines.clone();

        if let Some(end) = heredoc_end(line)
            && ahead.find(|line| line.trim() == end).is_some()
        {
            lines = ahead;
        }
    }

    kept.join("\n")
}

/// COMMAND with `0` for each `$((…))`: its brackets start no program.
fn without_sums(command: &str) -> String {
    let mut kept = String::new();
    let mut rest = command;

    while let Some((before, after)) = rest.split_once("$((") {
        kept.push_str(before);
        kept.push('0');
        rest = after.split_once("))").map_or("", |(_, rest)| rest);
    }

    kept + rest
}

/// The word that ends the heredoc LINE opens.
fn heredoc_end(line: &str) -> Option<&str> {
    let (_, rest) = line.split_once("<<")?;
    if rest.starts_with('<') {
        return None;
    }

    let word = rest
        .trim_start_matches(['-', ' '])
        .split([' ', ';', '|', '&', '>', ')'])
        .next()?
        .trim_matches(['\'', '"']);

    (!word.is_empty() && !word.starts_with(|first: char| first.is_ascii_digit())).then_some(word)
}

/// The script COMMAND hands to an interpreter in a heredoc, its language by the interpreter.
pub(crate) fn heredoc(command: &str) -> Option<(String, String)> {
    let mut lines = command.lines();
    let opening = lines.by_ref().find(|line| heredoc_end(line).is_some())?;
    let end = heredoc_end(opening)?;
    let rest: Vec<&str> = lines.collect();
    let text = &rest[..rest.iter().position(|line| line.trim() == end)?];
    let program = opening.split("<<").next().and_then(|before| programs(before).pop())?;

    Some((program.name().to_string(), text.join("\n")))
}

/// Git brings files into the worktree with COMMAND.
pub(crate) fn takes(command: &str) -> bool {
    programs(command)
        .iter()
        .any(|program| TAKES.contains(&program.git()) && !(program.git() == "stash" && program.has("list")))
}

/// COMMAND commits.
pub(crate) fn commits(command: &str) -> bool {
    programs(command).iter().any(|program| program.git() == "commit")
}

/// COMMAND does nothing but format: `cargo fmt` of `cd x && cargo fmt 2>&1 | tail`.
pub(crate) fn formatter(command: &str) -> Option<String> {
    let programs = programs(command);
    let formatter = programs.iter().find(|program| program.formats())?;
    let others = |program: &&Program| !program.formats() && !READERS.contains(&program.name());

    (programs.iter().filter(others).count() == 0).then(|| formatter.words[..formatter.words.len().min(2)].join(" "))
}

/// Programs that only show what another one printed or what is on the disk.
pub(crate) const READERS: [&str; 22] = [
    "cat", "head", "tail", "less", "bat", "ls", "eza", "tree", "wc", "sort", "uniq", "cut", "tr", "column", "nl",
    "file", "stat", "du", "echo", "printf", "basename", "dirname",
];

#[cfg(test)]
#[path = "outcome_command_tests.rs"]
mod tests;
