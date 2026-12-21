//! Everything else in the shell, and tools without a section of their own: the agent's sentence or
//! the programs; open, the command in steps and the end of its output.

use ratatui::text::Span;

use super::Site;
use super::body::Body;
use super::row::{Closed, Verdict, counted, one_line};
use crate::domain::outcome::command::programs;
use crate::domain::outcome::ended::{Ended, names};
use crate::features::chat::call_summary;
use crate::features::chat::run::{Call, Run};
use crate::ui::theme;

/// Lines of output an open row ends with.
pub(super) const TAIL: usize = 3;
/// The part of the whole output of call i.
pub(super) const OUTPUT: usize = 80_000;

/// The tool NAME without its server's prefix: `codehead thread`.
fn tool_label(name: &str) -> String {
    name.strip_prefix("mcp__")
        .map_or_else(|| name.to_string(), |rest| rest.replace("__", " ").replace('_', " "))
}

/// CALL in words: its description, the programs it ran, its tool.
pub(super) fn said(call: &Call) -> String {
    if call.command().is_empty() {
        let summary = call_summary(&call.name, &call.input);

        return one_line(&format!("{} {summary}", tool_label(&call.name)));
    }

    match call.text("description") {
        "" => program_names(call.command()),
        text => text.to_string(),
    }
}

/// Programs a row names before it counts them.
const NAMES: usize = 3;

/// The programs of COMMAND: `ss, ip, curl and 2 more`.
pub(super) fn program_names(command: &str) -> String {
    let names = names(command);
    if names.is_empty() {
        return programs(command)
            .first()
            .map_or_else(|| one_line(command), |program| one_line(&program.line()));
    }

    let shown = names[..names.len().min(NAMES)].join(", ");

    match names.len().saturating_sub(NAMES) {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

/// The line of OUTPUT that says what went wrong: one that names an error, else the last one.
pub(super) fn trouble(output: &str) -> String {
    let output = output.replace("<tool_use_error>", "").replace("</tool_use_error>", "");
    let said = |line: &&str| !line.is_empty() && !line.starts_with("… +");
    let lines = || output.lines().map(str::trim).filter(said);

    let tells = |line: &&str| {
        let line = line.to_lowercase();

        ["error", "fatal", "cannot", "permission denied"]
            .iter()
            .any(|word| line.starts_with(word))
            || ["not found", "no such file or directory", "permission denied"]
                .iter()
                .any(|word| line.ends_with(word))
    };

    lines()
        .find(tells)
        .or_else(|| lines().next_back())
        .map_or_default(one_line)
}

pub(super) fn closed(site: &Site<'_>, run: &Run) -> Closed {
    let Some(last) = run.last() else {
        return Closed::new("ran", "");
    };

    let object = match run.calls.as_slice() {
        [only] => said(only),
        [first, rest @ ..] => format!("{} and {} more", said(first), rest.len()),
        [] => String::new(),
    };

    if site.running(run) {
        let running = run.calls.iter().find(|call| call.running()).unwrap_or(last);

        return Closed::new("running", said(running)).verdict(Verdict::Runs);
    }

    let row = Closed::new("ran", object);

    // the trouble is the last call's: the row names it
    if last.ended().failed() {
        return Closed::new("ran", said(last))
            .quote(&trouble(last.logged()))
            .stands(last.ended().words().unwrap_or_default());
    }

    if let Some(words) = last.ended().words() {
        return row.stands(words);
    }

    let lines: usize = run.calls.iter().map(|call| call.read(&site.thread.id).lines).sum();

    if lines == 0 {
        row
    } else {
        row.fact(counted(lines, "line"))
    }
}

/// Calls somebody said no to.
pub(super) fn denied(run: &Run) -> Closed {
    let Some(call) = run.last() else {
        return Closed::new("denied", "");
    };

    let by = match call.ended() {
        Ended::Denied(by) => *by,
        _ => "",
    };

    Closed::new("denied", said(call)).stands(format!("by {by}"))
}

pub(super) fn body(run: &Run, body: &mut Body<'_, '_>) {
    for (i, call) in run.calls.iter().enumerate() {
        if run.calls.len() > 1 {
            body.line(vec![Span::styled(said(call), theme::text())]);
        }

        command(call, body);
        body.gap();
        body.output(OUTPUT + i, call, TAIL);
        body.gap();
    }
}

/// The command of CALL, a program per line.
pub(super) fn command(call: &Call, body: &mut Body<'_, '_>) {
    let programs = programs(call.command());

    if call.command().is_empty() || programs.is_empty() {
        let input = serde_json::to_string_pretty(&call.input).unwrap_or_default();

        body.label("input");
        body.deep(
            if call.command().is_empty() {
                &input
            } else {
                call.command()
            },
            theme::text(),
        );

        return;
    }

    body.label("command");

    for program in programs {
        body.deep(&program.line(), theme::text());
    }
}

#[cfg(test)]
#[path = "chat_sections_shell_tests.rs"]
mod tests;
