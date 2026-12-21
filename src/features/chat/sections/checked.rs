//! A check: its result; red, the cause first and every place; green after red, what was wrong and
//! the hunks that fixed it.

use ratatui::style::Modifier;
use ratatui::text::Span;

use super::Site;
use super::body::Body;
use super::diff::{self, Sheet};
use super::edited::{cut_part, short};
use super::row::{Closed, Verdict, counted, plus_minus, thousands};
use super::shell::OUTPUT;
use crate::domain::changes::FileDiff;
use crate::domain::outcome::causes::{Cause, Place};
use crate::domain::outcome::ended::Ended;
use crate::domain::outcome::{Sort, check_name};
use crate::features::chat::Item;
use crate::features::chat::run::{Call, Run};
use crate::ui::theme;

/// Causes, places of a cause and lines of output an open check shows.
const CAUSES: usize = 6;
const PLACES: usize = 5;
const TAIL: usize = 12;
/// Files of the fix, rows of 1 of them.
const FIXED: usize = 2;
const FIX_ROWS: usize = 12;
/// Lines a fix can be away from the place it fixed.
const NEAR: u32 = 12;
/// The parts: the places of cause i, the causes after the first ones, the other files of the fix.
const MORE_PLACES: usize = 1_000;
const MORE_CAUSES: usize = 2_000;
const MORE_FILES: usize = 3_000;

/// The checks CALL ran: `clippy, tests`.
fn names(call: &Call) -> String {
    let mut names: Vec<String> = Vec::new();

    for name in call.checks().iter().map(check_name) {
        if !names.contains(&name) {
            names.push(name);
        }
    }

    if names.is_empty() {
        super::shell::said(call)
    } else {
        names.join(", ")
    }
}

/// How much is wrong: `9 errors`, `3 failed`.
fn size(site: &Site<'_>, call: &Call) -> String {
    let told = call.read(&site.thread.id);

    match told.counts {
        Some((_, failed)) if failed > 0 => format!("{} failed", thousands(failed)),
        _ => {
            let places: usize = told.causes.iter().map(|cause| cause.places.len().max(1)).sum();

            if places == 0 {
                String::new()
            } else {
                counted(places, "error")
            }
        }
    }
}

/// The last call of RUN that was red before the present one.
fn was_red(run: &Run) -> Option<&Call> {
    let (_, before) = run.calls.split_last()?;

    before.iter().rfind(|call| call.ended().failed())
}

/// What a green or an unseen CALL says of itself: `2,058 passed`.
fn passed(site: &Site<'_>, call: &Call) -> Option<String> {
    let (passed, _) = call.read(&site.thread.id).counts?;

    Some(format!("{} passed", thousands(passed)))
}

pub(super) fn closed(site: &Site<'_>, run: &Run) -> Closed {
    let Some(last) = run.last() else {
        return Closed::new("checked", "");
    };

    let row = Closed::new("checked", names(last));

    if site.running(run) {
        let row = Closed::new("checking", names(last)).verdict(Verdict::Runs);

        return match was_red(run).map(|red| size(site, red)) {
            Some(wrong) if !wrong.is_empty() => row.quote(&format!("again, after {wrong}")),
            _ => row,
        };
    }

    let row = match last.ended() {
        Ended::Code(0) => green(site, run, last, row),
        Ended::Code(_) | Ended::Failed => red(site, last, row),
        Ended::Unseen => unseen(site, last, row),
        ended => row.stands(ended.words().unwrap_or_default()),
    };

    let proved = matches!(last.ended(), Ended::Code(_) | Ended::Failed);

    if run.stale && proved {
        row.stands("before the last edit")
    } else {
        row
    }
    .verdict(if proved {
        Verdict::of(!last.ended().failed(), run.stale)
    } else {
        Verdict::None
    })
}

fn green(site: &Site<'_>, run: &Run, call: &Call, row: Closed) -> Closed {
    let now = passed(site, call).unwrap_or_else(|| "clean".into());

    match was_red(run).map(|red| size(site, red)) {
        Some(wrong) if !wrong.is_empty() => row.fact(now).fact(format!("after {wrong}")),
        _ => row.fact(now),
    }
}

fn red(site: &Site<'_>, call: &Call, row: Closed) -> Closed {
    let told = call.read(&site.thread.id);
    let wrong = size(site, call);

    let Some(first) = told.causes.first() else {
        let code = call.ended().words().unwrap_or_default();
        let lines = counted(told.lines, "line");

        return row.quote(&wrong).stands(format!("{code}, {lines}"));
    };

    let more = match told.causes.len() - 1 {
        0 => String::new(),
        count => format!(" and {}", counted(count, "more cause")),
    };

    row.quote(&format!("{}{more}", first.title)).fact(wrong)
}

fn unseen(site: &Site<'_>, call: &Call, row: Closed) -> Closed {
    let said = match call.read(&site.thread.id).counts {
        Some((_, failed)) if failed > 0 => format!("the output says {} failed", thousands(failed)),
        Some((passed, _)) => format!("the output says {} passed", thousands(passed)),
        None => "no result".into(),
    };

    row.quote(&said).stands("no exit code")
}

pub(super) fn body(site: &Site<'_>, run: &Run, body: &mut Body<'_, '_>) {
    let Some(last) = run.last() else { return };
    let told = last.read(&site.thread.id);

    if *last.ended() != Ended::Code(0) && !told.causes.is_empty() {
        causes(&told.causes, body);
        return;
    }

    if let Some(red) = was_red(run).filter(|_| *last.ended() == Ended::Code(0)) {
        was(site, red, body);
        fixed(site, run, red, body);
        body.gap();
        return;
    }

    super::shell::command(last, body);
    body.gap();
    body.output(OUTPUT + run.calls.len() - 1, last, TAIL);
}

pub(super) fn causes(causes: &[Cause], body: &mut Body<'_, '_>) {
    let open = body.is_open(MORE_CAUSES, false);

    let shown = if open || causes.len() <= CAUSES + 1 {
        causes.len()
    } else {
        CAUSES
    };

    for (i, cause) in causes.iter().take(shown).enumerate() {
        one_cause(i, cause, body);
        body.gap();
    }

    if causes.len() > CAUSES + 1 {
        body.more(MORE_CAUSES, open, &counted(causes.len() - shown, "more cause"));
    }
}

/// `8 places, 3 files`.
fn spread(places: &[Place]) -> String {
    let mut files: Vec<&str> = places.iter().map(|place| place.file.as_str()).collect();

    files.sort_unstable();
    files.dedup();

    match (places.len(), files.len()) {
        (0, _) => String::new(),
        (count, 0 | 1) => counted(count, "place"),
        (count, files) => format!("{}, {}", counted(count, "place"), counted(files, "file")),
    }
}

fn one_cause(i: usize, cause: &Cause, body: &mut Body<'_, '_>) {
    let bold = theme::text().add_modifier(Modifier::BOLD);

    body.split(vec![Span::styled(cause.title.clone(), bold)], &spread(&cause.places));

    if !cause.help.is_empty() {
        body.deep(&cause.help, theme::muted());
    }

    let part = MORE_PLACES + i;
    let open = body.is_open(part, false);
    let long = cause.places.len() > PLACES + 1;
    let shown = if long && !open { PLACES } else { cause.places.len() };
    let labels: Vec<String> = cause.places[..shown].iter().map(label).collect();
    let wide = labels
        .iter()
        .map(|label| label.chars().count())
        .max()
        .unwrap_or(0)
        .min(36);

    for (place, label) in cause.places[..shown].iter().zip(labels) {
        let fill = format!("{label:<wide$}  ");

        body.field(
            "",
            vec![
                Span::styled(fill, theme::text()),
                Span::styled(place.code.trim().to_string(), theme::muted()),
            ],
        );
        body.link_place(&label, &place.file, place.line);
    }

    if long {
        body.more(part, open, &counted(cause.places.len() - shown, "more place"));
    }
}

/// `draw.rs:118`, with its folder where the name says nothing.
fn label(place: &Place) -> String {
    if place.line == 0 {
        short(&place.file)
    } else {
        format!("{}:{}", short(&place.file), place.line)
    }
}

/// What was wrong before, 1 line each.
fn was(site: &Site<'_>, red: &Call, body: &mut Body<'_, '_>) {
    let told = red.read(&site.thread.id);

    if told.causes.is_empty() {
        let how = red.ended().words().unwrap_or_default();

        body.field("was", vec![Span::styled(how, theme::text())]);
    }

    for (i, cause) in told.causes.iter().take(CAUSES).enumerate() {
        let spread = spread(&cause.places);

        let spread = if spread.is_empty() {
            spread
        } else {
            format!(", {spread}")
        };

        body.field(
            if i == 0 { "was" } else { "" },
            vec![
                Span::styled(cause.title.clone(), theme::text()),
                Span::styled(spread, theme::muted()),
            ],
        );
    }

    body.gap();
}

/// The hunks made between RED and the green call, near the places that were wrong.
fn fixed(site: &Site<'_>, run: &Run, red: &Call, body: &mut Body<'_, '_>) {
    let told = red.read(&site.thread.id);
    let places: Vec<&Place> = told.causes.iter().flat_map(|cause| &cause.places).collect();
    let until = run.end;
    let mut files: Vec<FileDiff> = Vec::new();

    for item in &site.thread.items {
        let Item::Run(edit) = item else { continue };
        let between = edit.agent == run.agent && edit.start < until && edit.end >= red.end;

        if edit.class.sort == Sort::Edited && between {
            files.extend(
                edit.patch(&site.thread.id)
                    .iter()
                    .filter_map(|file| near(file, &places)),
            );
        }
    }

    let open = body.is_open(MORE_FILES, false);
    let shown = if open { files.len() } else { files.len().min(FIXED) };

    for (i, file) in files.iter().take(shown).enumerate() {
        fix(i, file, body);
    }

    if files.len() > FIXED {
        body.more(MORE_FILES, open, &counted(files.len() - shown, "more file"));
    }
}

fn fix(i: usize, file: &FileDiff, body: &mut Body<'_, '_>) {
    let prefix = body.prefix(2);
    let left = vec![
        Span::styled("fixed in ", theme::muted()),
        Span::styled(file.path.clone(), theme::text()),
    ];

    body.split(left, &plus_minus(file.add, file.del));
    body.link_place(&file.path, &file.path, file.first_line() as usize);

    let rows = diff::rows(
        &Sheet {
            prefix: &prefix,
            room: body.room(),
            path: &file.path,
        },
        file,
    );

    cut_part(body, MORE_FILES + 1 + i, rows, FIX_ROWS);
    body.gap();
}

/// PATH and the place's FILE name 1 file: one ends in the other, whole folder names only.
fn same_file(path: &str, file: &str) -> bool {
    let (path, file) = (std::path::Path::new(path), std::path::Path::new(file));

    path.ends_with(file) || file.ends_with(path)
}

/// FILE with only its hunks at PLACES. None: it has none.
fn near(file: &FileDiff, places: &[&Place]) -> Option<FileDiff> {
    let here: Vec<u32> = places
        .iter()
        .filter(|place| same_file(&file.path, &place.file))
        .map(|place| u32::try_from(place.line).unwrap_or(0))
        .collect();
    let mut file = file.clone();

    file.hunks.retain(|hunk| {
        let lines = || hunk.lines.iter().filter_map(|line| line.old.or(line.new));
        let (first, last) = (lines().min().unwrap_or(0), lines().max().unwrap_or(0));

        here.iter()
            .any(|line| (first.saturating_sub(NEAR)..=last + NEAR).contains(line))
    });

    file.seal();

    (!file.hunks.is_empty()).then_some(file)
}

#[cfg(test)]
#[path = "chat_sections_checked_tests.rs"]
mod tests;
