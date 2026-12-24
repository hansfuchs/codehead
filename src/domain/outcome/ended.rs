//! How a call ended: from the exit code or the harness's own words, never from what a program printed.

use super::command::{Program, programs};
use crate::engine::store::effect::Ran;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Ended {
    #[default]
    Running,
    /// The exit code somebody saw.
    Code(i32),
    /// It ended, nobody saw how.
    Unseen,
    /// The tool says that it failed, without an exit code.
    Failed,
    /// The harness stopped it after these seconds.
    Timeout(u64),
    /// The owner stopped the turn.
    ByOwner,
    /// codehead ended before it did.
    WithCodehead,
    /// It never ran: who said no.
    Denied(&'static str),
}

impl Ended {
    /// A fact that stands in for the verdict: it stays in a narrow window.
    pub(crate) fn words(&self) -> Option<String> {
        Some(match self {
            Self::Running | Self::Code(0) | Self::Unseen => return None,
            Self::Code(code) => format!("exit {code}"),
            Self::Failed => "failed".into(),
            Self::Timeout(secs) => format!("stopped at {secs}s"),
            Self::ByOwner => "you stopped".into(),
            Self::WithCodehead => "codehead quit before it ended".into(),
            Self::Denied(by) => format!("by {by}"),
        })
    }

    /// Codehead knows that it did not do what it should.
    pub(crate) fn failed(&self) -> bool {
        matches!(self, Self::Code(code) if *code != 0) || *self == Self::Failed
    }
}

/// How a call of COMMAND (empty: 0 shell) ended, by the harness: OK, its OUTPUT.
pub(crate) fn by_harness(command: &str, ok: bool, output: &str) -> Ended {
    let head: String = output.chars().take(400).collect();
    if !ok && head.starts_with("Permission for this action was denied") {
        return Ended::Denied("auto mode");
    }

    if !ok && (head.starts_with("The user doesn't want") || head.contains("[Request interrupted by user")) {
        return if head.contains("tool use was rejected") {
            Ended::Denied("you")
        } else {
            Ended::ByOwner
        };
    }

    if !ok && let Some(secs) = timeout(&head) {
        return Ended::Timeout(secs);
    }

    if ok {
        return if is_plain(command) {
            Ended::Code(0)
        } else {
            Ended::Unseen
        };
    }

    let code = head
        .strip_prefix("Exit code ")
        .and_then(|rest| rest.split(|letter: char| !letter.is_ascii_digit()).next())
        .and_then(|code| code.parse().ok());

    match code {
        Some(code) if is_plain(command) => Ended::Code(code),
        Some(_) if !command.is_empty() && !super::checks(command).is_empty() => Ended::Unseen,
        Some(code) => Ended::Code(code),
        None => Ended::Failed,
    }
}

/// `Command timed out after 2m 0.0s`: 120.
fn timeout(output: &str) -> Option<u64> {
    // at a line's start: a program's own `net timed out after 30s` is its output
    let rest = output
        .lines()
        .find_map(|line| line.strip_prefix("Command timed out after "))?;
    let mut secs = 0.0;

    for word in rest.split([' ', '\n', ',']).take(3) {
        let number = word.trim_end_matches(|letter: char| letter.is_alphabetic() || letter == '.');
        let value: f64 = number.parse().unwrap_or(0.0);

        secs += match word.trim_start_matches(|letter: char| letter.is_ascii_digit() || letter == '.') {
            unit if unit.starts_with("ms") => value / 1000.0,
            unit if unit.starts_with('m') => value * 60.0,
            unit if unit.starts_with('h') => value * 3600.0,
            unit if unit.starts_with('s') => value,
            _ => 0.0,
        };
    }

    (secs > 0.0).then_some(secs as u64)
}

/// The exit code of the shell is the one of the program: 0 pipe, 0 `;`, 0 `||`, 0 `&`.
pub(crate) fn is_plain(command: &str) -> bool {
    let quoted = command.replace("&&", " ").replace("2>&1", " ").replace("&>", " ");
    let mut quote = None;

    let outside = quoted.trim().chars().any(|letter| {
        match quote {
            Some(open) if open == letter => quote = None,
            None if matches!(letter, '"' | '\'') => quote = Some(letter),
            _ => {}
        }

        quote.is_none() && matches!(letter, '|' | ';' | '&' | '\n')
    });

    !outside
}

/// The exit code of PROGRAM among what the stand-in saw.
pub(crate) fn seen<'ran>(program: &Program, ran: &'ran [Ran]) -> Option<&'ran Ran> {
    ran.iter().rev().find(|ran| same(program, &ran.words))
}

/// WORDS is how PROGRAM was started: the same program and arguments.
pub(crate) fn same(program: &Program, words: &[String]) -> bool {
    words.first().is_some_and(|first| super::base(first) == program.name()) && words[1..] == program.words[1..]
}

/// How the CHECKS of COMMAND ended together: every one green, or the first red one.
pub(crate) fn of_checks(checks: &[Program], ran: &[Ran], harness: Ended) -> Ended {
    if checks.is_empty() || matches!(harness, Ended::Timeout(_) | Ended::ByOwner | Ended::Denied(_)) {
        return harness;
    }

    let codes: Vec<Option<i32>> = checks.iter().map(|check| seen(check, ran)?.code).collect();
    if let Some(code) = codes.iter().flatten().find(|code| **code != 0) {
        return Ended::Code(*code);
    }

    if codes.iter().all(Option::is_some) {
        return Ended::Code(0);
    }

    harness
}

/// Programs that only prepare or filter what another one does.
const PLUMBING: [&str; 36] = [
    "[", "[[", "awk", "grep", "rg", "sed", "jq", "find", "diff", "bash", "break", "chmod", "continue", "cp", "date",
    "exit", "kill", "ln", "mkdir", "mktemp", "mv", "pgrep", "pkill", "read", "return", "rm", "seq", "sh", "tee",
    "test", "touch", "type", "which", "xargs", "zsh", "function",
];

/// The programs COMMAND starts that the owner would name, each once; the plumbing only when it is all there is.
pub(crate) fn names(command: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();

    for program in programs(command).iter().filter(|program| is_name(program.name())) {
        let name = if program.git().is_empty() {
            program.name().to_string()
        } else {
            format!("git {}", program.git())
        };

        if !names.contains(&name) && !super::command::READERS.contains(&program.name()) {
            names.push(name);
        }
    }

    if names.iter().any(|name| !PLUMBING.contains(&name.as_str())) {
        names.retain(|name| !PLUMBING.contains(&name.as_str()));
    }

    if let [only] = names.as_mut_slice()
        && let Some(task) = task_of(command, only)
    {
        *only = format!("{only} {task}");
    }

    names
}

/// What NAME does in COMMAND, when its 1st word says so: `install` of `pnpm install`.
fn task_of(command: &str, name: &str) -> Option<String> {
    let programs = programs(command);
    let program = programs.iter().find(|program| program.name() == name)?;

    program
        .arguments()
        .next()
        .filter(|word| is_name(word) && !word.contains(['/', ' ', '(']))
        .map(String::from)
}

/// WORD can be a program: 0 `$run`, 0 `%s`, 0 number.
fn is_name(word: &str) -> bool {
    word.len() > 1
        && word.starts_with(|first: char| first.is_ascii_alphabetic() || first == '[')
        && !word.contains(['$', '`', '%', '*', '{', '=', ',', ':'])
}

#[cfg(test)]
#[path = "outcome_ended_tests.rs"]
mod tests;
