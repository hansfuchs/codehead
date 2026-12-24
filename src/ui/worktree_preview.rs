//! Deletes threads with their worktrees and branches; the lines say what went and what stayed.

use crate::domain::naming::counted;
use crate::domain::threads::{
    Worktree, current_branch, delete_thread, drop_nested_worktrees, drop_worktree, git, in_use, repo_of, stash_all,
    stop_thread, unpushed,
};
use crate::engine::store;
use crate::ui::theme;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use std::path::Path;

/// What a delete did, line by line, and its 1st failure.
#[derive(Default)]
struct Report {
    lines: Vec<Line<'static>>,
    error: Option<String>,
}

impl Report {
    fn say(&mut self, text: &str) {
        self.lines.push(Line::raw(format!("  {text}")));
    }

    fn warn(&mut self, text: &str) {
        self.lines
            .push(Line::styled(format!("  {text}"), theme::fg(theme::pal().caution())));
    }

    fn fail(&mut self, text: String) {
        self.lines.push(Line::styled(
            format!("  {text}"),
            Style::default().fg(theme::pal().error()),
        ));
        self.error.get_or_insert(text);
    }
}

/// Deletes the threads of ITEMS, their worktrees (uncommitted files → git stash) and branches with 0 unpushed commits.
/// The 2nd value: the 1st failure, None when each thread went.
pub(crate) fn remove(repo: &Path, items: &[Worktree], logs: &Path) -> (Vec<Line<'static>>, Option<String>) {
    let mut report = Report::default();

    for worktree in items {
        remove_worktree(repo, logs, &mut report, worktree);
    }

    (report.lines, report.error)
}

fn remove_worktree(repo: &Path, logs: &Path, report: &mut Report, worktree: &Worktree) {
    let dir = Path::new(&worktree.path);

    report.lines.push(Line::from(vec![
        Span::styled(worktree.label(), theme::bold()),
        Span::styled(format!("  {}", worktree.path), theme::muted()),
    ]));

    // in place: the dir is not ours
    if !worktree.linked {
        delete_record(worktree, logs, report, " · dir kept (in place)");
        return;
    }

    if !dir.exists() {
        report.fail("skip: worktree gone".into());
        return;
    }

    let id = worktree.thread.as_ref().map_or("", |thread| thread.id.as_str());

    if in_use(dir, id) {
        if worktree.thread.is_some() {
            delete_record(worktree, logs, report, " · dir kept: another open thread works in it");
        } else {
            report.fail("skip: an open thread works in it".into());
        }

        return;
    }

    let repo = repo_of(dir).unwrap_or_else(|| repo.to_path_buf());
    let head = current_branch(dir);

    // read before the drop: the dir answers for its HEAD
    let ahead = unpushed(if head.is_empty() { "(detached)" } else { &head }, dir);

    if head.is_empty() && ahead != Some(0) {
        report.fail(match ahead {
            Some(count) => format!(
                "skip: detached HEAD with {}, a delete loses them",
                counted(count, "unpushed commit")
            ),
            None => "skip: detached HEAD, git can't tell its unpushed commits".into(),
        });
        return;
    }

    if let Err(why) = drop_dir(&repo, dir, worktree, report) {
        report.fail(why);
        return;
    }

    delete_record(worktree, logs, report, "");

    if !head.is_empty() {
        remove_branch(&repo, &head, head == worktree.branch, ahead, report);
    }
}

/// Stops what works in DIR, then drops it. Err: DIR stays, and so must its thread.
fn drop_dir(repo: &Path, dir: &Path, worktree: &Worktree, report: &mut Report) -> Result<(), String> {
    // agents and shells first: a file they write after the stash would be lost
    if let Some(thread) = &worktree.thread {
        stop_thread(&thread.id);
    }

    crate::domain::terminals::end_in(dir);
    teardown(worktree, report);

    let msg = format!("codehead: {} before worktree removal", worktree.branch);
    let stashed = stash_all(dir, &msg).map_err(|why| format!("skip: {why}"))?;

    if stashed > 0 {
        report.warn(&format!("{} stashed: \"{msg}\"", counted(stashed, "uncommitted file")));
    }

    let mut done = Vec::new();
    let nested = drop_nested_worktrees(dir, &mut done);

    for line in done {
        report.say(&line);
    }

    nested.map_err(|why| format!("skip: {why}"))?;
    drop_worktree(repo, dir).map_err(|error| format!("worktree: {error}"))?;
    report.say("worktree removed");

    Ok(())
}

/// Deletes the thread of WORKTREE from the store, with its host's log. SUFFIX: what happens to its dir.
fn delete_record(worktree: &Worktree, logs: &Path, report: &mut Report, suffix: &str) {
    let Some(thread) = &worktree.thread else {
        return;
    };

    let short: String = thread.id.chars().take(12).collect();

    if !delete_thread(&thread.id) {
        report.fail(format!("thread {short}: delete failed{suffix}"));
        return;
    }

    report.say(&format!("thread {short}: deleted{suffix}"));
    let _ = std::fs::remove_file(logs.join(format!("host-{}.log", thread.id)));
}

/// The teardown script (docker down, test DB …), before the worktree goes.
fn teardown(worktree: &Worktree, report: &mut Report) {
    let ran = worktree
        .thread
        .as_ref()
        .and_then(|thread| store::load(&thread.id))
        .and_then(|thread| crate::infra::worktree_setup::run_teardown(&thread));
    let Some((label, ok, output)) = ran else {
        return;
    };

    if ok {
        report.say(&format!("{label}: ran"));
        return;
    }

    report.warn(&format!("{label}: failed"));

    let lines: Vec<&str> = output.lines().collect();

    for line in &lines[lines.len().saturating_sub(3)..] {
        report.lines.push(Line::styled(format!("    {line}"), theme::muted()));
    }
}

/// OWN: BRANCH is the one the owner saw on the row. AHEAD: its unpushed commits (None: git can't tell).
fn remove_branch(repo: &Path, branch: &str, own: bool, ahead: Option<usize>, report: &mut Report) {
    match ahead {
        _ if !own => report.warn(&format!("branch {branch} kept: not the thread's branch")),
        None => report.warn("branch kept: git can't tell its unpushed commits"),
        Some(0) => {
            let (ok, _, err) = git(repo, &["branch", "-D", "--", branch]);

            if ok {
                report.say("branch deleted");
            } else {
                report.warn(&format!("branch kept: {}", err.trim()));
            }
        }
        Some(count) => report.warn(&format!("branch kept: {}", counted(count, "unpushed commit"))),
    }
}

#[cfg(test)]
#[path = "worktree_preview_tests.rs"]
mod tests;
