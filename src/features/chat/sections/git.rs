//! A commit: its message and the way to its files. What git brought from elsewhere: how much.

use ratatui::text::Span;

use super::Site;
use super::body::Body;
use super::row::{Closed, Verdict, counted, plus_minus};
use super::shell::{self, OUTPUT, trouble};
use crate::domain::outcome::Sort;
use crate::domain::outcome::command::{Program, heredoc, programs};
use crate::features::chat::run::{Call, Run};
use crate::ui::theme;

/// The link that opens a commit in the changes view, its hash behind it.
pub(crate) const COMMIT: &str = "codehead://changes/";

/// The message a `git commit` COMMAND gives, 0 trailers of tools.
fn message(command: &str) -> String {
    let words = programs(command)
        .into_iter()
        .find(|program| program.git() == "commit")
        .map_or_default(|program| program.words);

    let parts: Vec<&str> = words
        .iter()
        .zip(words.iter().skip(1))
        .filter(|(flag, _)| {
            flag.starts_with('-') && !flag.starts_with("--") && flag.ends_with('m') || *flag == "--message"
        })
        .map(|(_, text)| text.as_str())
        .collect();

    let text = match heredoc(command).filter(|(program, _)| matches!(program.as_str(), "git" | "cat")) {
        Some((_, text)) if parts.is_empty() || parts.iter().any(|part| part.contains("<<")) => text,
        _ => parts.join("\n\n"),
    };

    text.lines()
        .filter(|line| !line.starts_with("Co-Authored-By:") && !line.starts_with("🤖"))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

/// The subject in git's answer: `[main a65ed3f] ci: run the editor tests`.
fn answered(output: &str) -> Option<&str> {
    let hash = |head: &str| head.rsplit(' ').next().is_some_and(|word| word.len() >= 7);

    output.lines().find_map(|line| {
        let (head, subject) = line.strip_prefix('[')?.split_once("] ")?;

        hash(head).then_some(subject)
    })
}

pub(super) fn closed(site: &Site<'_>, run: &Run) -> Closed {
    let commit = run.class.sort == Sort::Committed;

    let Some(last) = run.last() else {
        return Closed::new("committed", "");
    };

    if site.running(run) {
        let verb = if commit { "committing" } else { "running" };
        let message = message(last.command());
        let object = message.lines().next().map_or_else(|| shell::said(last), String::from);

        return Closed::new(verb, object).verdict(Verdict::Runs);
    }

    if last.ended().failed() || last.ended().words().is_some() {
        return Closed::new("ran", shell::program_names(last.command()))
            .quote(&trouble(last.logged()))
            .stands(last.ended().words().unwrap_or_default());
    }

    if commit { committed(last) } else { took(last) }
}

fn committed(call: &Call) -> Closed {
    let message = message(call.command());

    let Some(head) = &call.head else {
        let subject = answered(call.logged()).or_else(|| message.lines().next());

        return Closed {
            lit: true,
            ..Closed::new("committed", subject.unwrap_or("a change"))
        };
    };

    let row = Closed::new("committed", head.subject.clone())
        .fact(counted(head.files, "file"))
        .fact(plus_minus(head.add, head.del));

    let row = match head.commits {
        0 | 1 => row,
        count => row.quote(&format!("and {}", counted(count - 1, "more commit"))),
    };

    Closed { lit: true, ..row }
}

/// What PROGRAM (`git merge`, `git pull origin main`, …) took: its first argument, of a pull the last one.
fn source(program: &Program) -> Option<String> {
    let of_option = |word: &str| ["-m", "-s", "-X", "-F", "--strategy", "--strategy-option"].contains(&word);
    let at = program.words.iter().position(|word| word == program.git())? + 1;
    let words = &program.words[at..];

    let mut names = words
        .iter()
        .enumerate()
        .filter(|(i, word)| !word.starts_with('-') && (*i == 0 || !of_option(&words[i - 1])))
        .map(|(_, word)| word.clone());

    if program.git() == "pull" {
        names.next_back()
    } else {
        names.next()
    }
}

fn took(call: &Call) -> Closed {
    let Some(head) = &call.head else {
        return Closed::new("ran", shell::said(call));
    };

    let from = programs(call.command())
        .iter()
        .find(|program| ["merge", "rebase", "cherry-pick", "pull"].contains(&program.git()))
        .and_then(source);

    let made = programs(call.command()).iter().any(|program| {
        ["checkout", "switch"].contains(&program.git()) && ["-b", "-B", "-c", "-C"].iter().any(|flag| program.has(flag))
    });

    match (head.commits, from) {
        (0, _) if made => Closed::new("made", head.branch.clone()),
        (0, _) => Closed::new("went to", head.branch.clone()),
        (count, Some(from)) => Closed::new("took", format!("{} from {from}", counted(count, "commit"))),
        (count, None) => Closed::new("took", counted(count, "commit")),
    }
    .fact(plus_minus(head.add, head.del))
}

pub(super) fn body(run: &Run, body: &mut Body<'_, '_>) {
    let Some(last) = run.last() else { return };
    let message = message(last.command());
    let text = message.split_once('\n').map_or("", |(_, rest)| rest.trim());

    if run.class.sort != Sort::Committed || last.ended().failed() {
        shell::command(last, body);
        body.gap();
        body.output(OUTPUT + run.calls.len() - 1, last, 8);

        return;
    }

    if !text.is_empty() {
        body.markdown(text);
        body.gap();
    }

    if let Some(head) = &last.head {
        let files = format!("{} in the changes view", counted(head.files, "file"));
        let wide = Span::raw(files.as_str()).width();
        let short: String = head.hash.chars().take(7).collect();

        let on = if head.branch.is_empty() {
            short
        } else {
            format!("{short} on {}", head.branch)
        };

        body.line(vec![
            Span::styled(files, theme::fg(theme::pal().info())),
            Span::styled(format!("   {on}"), theme::muted()),
        ]);
        body.link(0, wide, format!("{COMMIT}{}", head.hash));
    }
}

#[cfg(test)]
#[path = "chat_sections_git_tests.rs"]
mod tests;
