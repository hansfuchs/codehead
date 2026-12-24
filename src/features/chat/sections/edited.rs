//! Files an agent changed: which ones and how much; open: their hunks and what was done without a hand.

use ratatui::text::Span;

use super::body::{Body, place_url};
use super::diff::{self, Sheet};
use super::row::{Closed, Verdict, counted, plus_minus, thousands};
use super::shell::trouble;
use super::{Site, prose, trail};
use crate::domain::changes::{Cat, FileDiff};
use crate::domain::outcome::command::formatter;
use crate::engine::effects::patches::is_prose;
use crate::engine::store::effect::{Touched, What};
use crate::features::chat::run::{Call, Run};
use crate::features::chat::{call_diff, memo};
use crate::ui::theme;

/// Rows of hunks an opened section shows before its next files stay closed.
const OPEN_ROWS: usize = 24;
/// Rows of 1 file: a new one, a changed one.
const NEW_ROWS: usize = 20;
const FILE_ROWS: usize = 80;
/// The parts behind the files: the rest of file i, the other files, what it read before.
const REST: usize = 10_000;
const OTHERS: usize = 90_000;
pub(super) const READ: usize = 90_001;

/// Files named on the closed row.
const NAMED: usize = 2;

/// The files RUN changed: what git saw, else what its edit tools say.
fn files(site: &Site<'_>, run: &Run) -> Vec<Touched> {
    if run.effect.is_some() {
        return run.files().to_vec();
    }

    run.patch(&site.thread.id)
        .iter()
        .map(|file| Touched {
            path: file.path.clone(),
            add: file.add,
            del: file.del,
            ..Touched::default()
        })
        .collect()
}

/// The file's name; with its folder where the name says nothing (`chat/mod.rs`).
pub(super) fn short(path: &str) -> String {
    let parts: Vec<&str> = path.trim_end_matches('/').rsplit('/').take(2).collect();

    let plain = |name: &str| {
        let stem = name.split('.').next().unwrap_or(name);

        ["mod", "index", "main", "lib", "page", "layout", "route", "__init__"].contains(&stem)
    };

    match parts.as_slice() {
        [name, folder] if plain(name) && !folder.is_empty() => format!("{folder}/{name}"),
        [name, ..] => (*name).to_string(),
        [] => path.to_string(),
    }
}

/// The program that formatted RUN's files.
fn formatted_by(run: &Run) -> Option<String> {
    run.calls.iter().find_map(|call| formatter(call.command()))
}

pub(super) fn generated(path: &str) -> bool {
    crate::domain::changes::categorize(path) == Cat::Generated
}

/// `a.rs, b.rs and 6 more`, the most changed first.
fn names(files: &[&Touched]) -> String {
    let named: Vec<String> = files.iter().take(NAMED).map(|file| short(&file.path)).collect();

    match (files.len(), named.as_slice()) {
        (2, [first, second]) => format!("{first} and {second}"),
        (count, _) if count > NAMED => format!("{} and {} more", named.join(", "), thousands(count - NAMED)),
        _ => named.join(", "),
    }
}

/// How a change without a hand is called.
fn done(what: What) -> &'static str {
    match what {
        What::Deleted => "deleted",
        What::Renamed => "renamed",
        What::Binary => "changed",
        What::Back => "put back",
        What::Edited | What::New => "edited",
    }
}

/// `1 deleted, 2 renamed` of FILES, without WHAT.
fn others(files: &[Touched], but: What) -> String {
    [What::Deleted, What::Renamed, What::Binary]
        .into_iter()
        .filter(|what| *what != but)
        .filter_map(|what| {
            let count = files.iter().filter(|file| file.what == what).count();
            let word = if what == What::Binary { "binary" } else { done(what) };

            (count > 0).then(|| format!("{} {word}", thousands(count)))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub(super) fn closed(site: &Site<'_>, run: &Run) -> Closed {
    let files = files(site, run);
    let running = site.running(run);

    if files.is_empty() {
        return without_files(run, running);
    }

    let add = files.iter().map(|file| file.add).sum();
    let del = files.iter().map(|file| file.del).sum();
    let mut hand: Vec<&Touched> = files
        .iter()
        .filter(|file| matches!(file.what, What::Edited | What::New))
        .collect();

    hand.sort_by_key(|file| (generated(&file.path), std::cmp::Reverse(file.add + file.del)));

    let row = if let Some(program) = formatted_by(run).filter(|_| !hand.is_empty()) {
        let object = if hand.len() == 1 {
            short(&hand[0].path)
        } else {
            counted(hand.len(), "file")
        };

        return Closed::new("formatted", object).fact(format!("by {program}"));
    } else if hand.is_empty() {
        by_kind(&files)
    } else {
        by_hand(run, &files, &hand)
    };

    let row = if row.facts.iter().any(|fact| fact.keep) {
        row
    } else {
        row.fact(plus_minus(add, del))
    };

    if running {
        Closed {
            verb: Span::styled("editing", theme::muted()),
            ..row.verdict(Verdict::Runs)
        }
    } else {
        row
    }
}

fn without_files(run: &Run, running: bool) -> Closed {
    let path = run
        .calls
        .iter()
        .rev()
        .map(target)
        .find(|path| !path.is_empty())
        .unwrap_or_default();

    let name = if path.is_empty() {
        "a file".to_string()
    } else {
        short(path)
    };

    if running {
        return Closed::new("editing", name).verdict(Verdict::Runs);
    }

    let failed = run.last().filter(|call| call.ended().failed());
    let row = Closed::new("edited", name).quote(&failed.map_or_default(|call| trouble(call.logged())));

    match run.last().and_then(|call| call.ended().words()) {
        Some(words) => row.stands(words),
        None => row.stands("changed nothing"),
    }
}

fn target(call: &Call) -> &str {
    let path = call.text("file_path");

    if path.is_empty() {
        call.text("notebook_path")
    } else {
        path
    }
}

/// Files nobody edited by hand, the strongest change first: a delete is never left out.
fn by_kind(files: &[Touched]) -> Closed {
    let kinds = [What::Deleted, What::Renamed, What::Binary, What::Back];
    let what = kinds
        .into_iter()
        .find(|what| files.iter().any(|file| file.what == *what))
        .unwrap_or_default();
    let named: Vec<&Touched> = files.iter().filter(|file| file.what == what).collect();

    if what == What::Back {
        return Closed::new("edited", names(&named)).stands("changed and put back");
    }

    let also = others(files, what);
    let row = Closed::new(done(what), names(&named));

    if also.is_empty() {
        row
    } else {
        row.quote(&format!("also {also}"))
    }
}

fn by_hand(run: &Run, files: &[Touched], hand: &[&Touched]) -> Closed {
    let prose = hand.iter().all(|file| is_prose(&file.path));
    let new = hand.iter().all(|file| file.what == What::New);

    let verb = match (prose, new) {
        (true, true) => "wrote",
        (true, false) => "rewrote",
        _ => "edited",
    };

    let mut object = names(hand);
    let also = others(files, What::Edited);

    if !also.is_empty() {
        object = format!("{object}, {also}");
    }

    let row = Closed::new(verb, object);
    let note = &hand[0].note;
    if hand.len() == 1 && hand[0].add + hand[0].del == 0 && !note.is_empty() {
        return row.stands(note.clone());
    }

    if run
        .calls
        .iter()
        .any(|call| crate::engine::subagents::is_sub_tool(&call.name))
    {
        return row.quote("by a subagent");
    }

    if run.effect.as_ref().is_some_and(|effect| effect.turn) {
        return row.quote("the whole turn");
    }

    if files.len() == 1 && run.calls.len() > 1 {
        return row.quote(&format!("in {} steps", run.calls.len()));
    }

    row
}

pub(super) fn body(site: &Site<'_>, run: &Run, body: &mut Body<'_, '_>) {
    let patch = run.patch(&site.thread.id);
    let files = files(site, run);

    let what = |path: &str| {
        files
            .iter()
            .find(|file| file.path == path)
            .map_or(What::Edited, |file| file.what)
    };

    let hand = |file: &&FileDiff| matches!(what(&file.path), What::Edited | What::New) && !generated(&file.path);
    let mut shown: Vec<&FileDiff> = patch.iter().filter(hand).collect();

    shown.sort_by_key(|file| std::cmp::Reverse(file.add + file.del));

    if formatted_by(run).is_none() {
        for (i, file) in shown.iter().enumerate() {
            file_part(body, i, file, what(&file.path) == What::New);
        }
    }

    if files.is_empty() && patch.is_empty() {
        attempt(run, body);
    }

    not_recorded(run, &files, &patch, body);
    other_lines(run, &files, body);
    read_before(site, run, body);
}

/// A thread from before codehead kept patches, or a patch over its limit.
fn not_recorded(run: &Run, files: &[Touched], patch: &[FileDiff], body: &mut Body<'_, '_>) {
    let edited = files
        .iter()
        .filter(|file| matches!(file.what, What::Edited | What::New));
    let missing = edited.filter(|file| file.add + file.del > 0 && !patch.iter().any(|known| known.path == file.path));
    if formatted_by(run).is_some() || missing.count() == 0 {
        return;
    }

    body.label(if patch.is_empty() {
        "the hunks were not recorded"
    } else {
        "the other hunks were not recorded"
    });
    body.gap();
}

/// An edit that never landed: what its tool said, what it would have changed.
fn attempt(run: &Run, body: &mut Body<'_, '_>) {
    let Some(call) = run.calls.iter().rev().find(|call| call.ended().failed()) else {
        return;
    };

    body.field("it said", vec![Span::styled(trouble(call.logged()), theme::text())]);
    body.gap();

    if let Some(file) = call_diff::file_diff(call) {
        file_part(body, 0, &file, false);
    }
}

/// The names the hunks of FILE are in: `draw_rows, draw_search`.
fn places(file: &FileDiff) -> String {
    let mut names: Vec<String> = Vec::new();

    for name in file.hunks.iter().filter_map(|hunk| name_of(&hunk.ctx)) {
        if !names.contains(&name) {
            names.push(name);
        }
    }

    names.truncate(3);
    names.join(", ")
}

/// `draw_rows` of `pub(crate) fn draw_rows(frame: &mut Frame) {`.
fn name_of(context: &str) -> Option<String> {
    let word = |text: &str| -> String {
        text.chars()
            .take_while(|letter| letter.is_alphanumeric() || matches!(letter, '_' | ':' | '-'))
            .collect()
    };

    let words: Vec<&str> = context.split_whitespace().collect();

    let keyword = |text: &&str| {
        [
            "fn",
            "def",
            "class",
            "struct",
            "enum",
            "impl",
            "trait",
            "mod",
            "function",
            "func",
            "interface",
            "type",
            "const",
            "let",
        ]
        .contains(text)
    };

    let name = words
        .iter()
        .position(keyword)
        .and_then(|at| {
            words[at + 1..]
                .iter()
                .find(|next| !keyword(next) && !["mut", "unsafe", "async", "static"].contains(next))
        })
        .map(|next| word(next))?;

    (!name.is_empty()).then_some(name)
}

fn file_part(body: &mut Body<'_, '_>, part: usize, file: &FileDiff, new: bool) {
    let open = body.is_open(part, part == 0 || body.rows.len() < OPEN_ROWS);
    let mut left = vec![Span::styled(file.path.clone(), theme::text())];
    let places = if new { "new file".into() } else { places(file) };

    if !places.is_empty() {
        left.push(Span::styled(format!("  {places}"), theme::muted()));
    }

    body.head(part, open, left, &plus_minus(file.add, file.del));
    body.link(
        2,
        2 + Span::raw(file.path.as_str()).width(),
        place_url(&file.path, file.first_line() as usize),
    );

    if !open {
        return;
    }

    if is_prose(&file.path) && prose::draw(body, part, file) {
        body.gap();
        return;
    }

    let prefix = body.prefix(2);

    let rows = memo::diff(file, body.site.width, &prefix, || {
        diff::rows(
            &Sheet {
                prefix: &prefix,
                room: body.room(),
                path: &file.path,
            },
            file,
        )
    });

    cut_part(body, REST + part, rows, if new { NEW_ROWS } else { FILE_ROWS });
    body.gap();
}

/// ROWS, the ones after LIMIT behind part PART.
pub(super) fn cut_part(body: &mut Body<'_, '_>, part: usize, mut rows: Vec<crate::ui::markdown::Row>, limit: usize) {
    // a rest of 2 rows would cost 1 for its own line
    if rows.len() <= limit + 2 {
        body.rows.extend(rows);
        return;
    }

    let rest = rows.split_off(limit);
    let open = body.is_open(part, false);
    let more = format!("{} more lines", thousands(rest.len()));

    body.rows.extend(rows);

    if open {
        body.rows.extend(rest);
    }

    body.more(part, open, &more);
}

/// What happened without a hand: 1 line per file, formatted ones as 1.
fn other_lines(run: &Run, files: &[Touched], body: &mut Body<'_, '_>) {
    let at = body.rows.len();

    if let Some(program) = formatted_by(run) {
        let names: Vec<String> = files.iter().map(|file| short(&file.path)).collect();

        body.field(
            "formatted",
            vec![Span::styled(counted(files.len(), "file"), theme::text())],
        );
        body.deep(&format!("only spaces and line breaks, by {program}"), theme::muted());
        body.deep(&names.join(", "), theme::muted());
        body.gap();

        return;
    }

    let mut rows: Vec<(&'static str, &Touched, String)> = files.iter().filter_map(other_line).collect();

    rows.sort_by_key(|(word, _, _)| {
        ["deleted", "renamed", "mode", "changed"]
            .iter()
            .position(|known| known == word)
            .unwrap_or(usize::MAX)
    });

    let long = rows.len() > 12;
    let open = body.is_open(OTHERS, false);
    let hidden = rows.len().saturating_sub(10);

    if long && !open {
        rows.truncate(10);
    }

    for (word, file, note) in rows {
        let name = &file.path;

        body.field(
            word,
            vec![
                Span::styled(format!("{name:<36}  "), theme::text()),
                Span::styled(note, theme::muted()),
            ],
        );
    }

    if long {
        body.more(OTHERS, open, &format!("{hidden} more files"));
    }

    let theirs = run.effect.as_ref().map_or(&[][..], |effect| &effect.others);

    if !theirs.is_empty() {
        let names = theirs.join(", ");
        let were = if theirs.len() == 1 { "was" } else { "were" };

        body.label(format!("{names} {were} working in the folder too"));
    }

    if body.rows.len() > at {
        body.gap();
    }
}

fn other_line(file: &Touched) -> Option<(&'static str, &Touched, String)> {
    let lines = counted(file.del, "line");

    match file.what {
        What::Deleted => Some(("deleted", file, if file.del > 0 { lines } else { file.note.clone() })),
        What::Renamed => Some(("renamed", file, file.note.clone())),
        What::Binary => Some(("changed", file, file.note.clone())),
        What::Back => Some(("put back", file, String::new())),
        _ if generated(&file.path) => Some(("generated", file, plus_minus(file.add, file.del))),
        _ if file.add + file.del == 0 && !file.note.is_empty() => Some(("mode", file, file.note.clone())),
        _ => None,
    }
}

/// The trail of the stretch, behind 1 line: an edited row stands for the looking before it.
fn read_before(site: &Site<'_>, run: &Run, body: &mut Body<'_, '_>) {
    let Some(looked) = site.looked_before(run) else {
        return;
    };

    let open = body.is_open(READ, false);
    let label = format!("read before: {}", trail::counts(looked));

    body.head(READ, open, vec![Span::styled(label, theme::muted())], "");

    if open {
        trail::steps(site, looked, body);
    }
}

#[cfg(test)]
#[path = "chat_sections_edited_tests.rs"]
mod tests;
