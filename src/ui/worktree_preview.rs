use crate::domain::threads::{Worktree, delete_thread, drop_worktree, git, repo_of, unpushed};
use crate::engine::store;
use crate::ui::theme;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use std::path::Path;
/// Delete thread, remove worktree (uncommitted files → git stash), delete branch with 0 unpushed commits.
pub(crate) fn remove(repo: &Path, items: &[Worktree], logs: &Path) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    let danger = Style::default().fg(theme::pal().error());
    let warn = theme::fg(theme::pal().caution());

    for worktree in items {
        remove_worktree(repo, logs, &mut out, danger, warn, worktree);
    }

    out
}

fn remove_worktree(
    repo: &Path,
    logs: &Path,
    out: &mut Vec<Line<'static>>,
    danger: Style,
    warn: Style,
    worktree: &Worktree,
) {
    let dir = Path::new(&worktree.path);

    out.push(Line::from(vec![
        Span::styled(worktree.label(), theme::bold()),
        Span::styled(format!("  {}", worktree.path), theme::muted()),
    ]));

    if !worktree.linked {
        // in place: the dir is not ours. Delete the thread only.
        delete_in_place(worktree, out);

        return;
    }

    if !dir.exists() {
        out.push(Line::styled("  skip: worktree gone", theme::muted()));
        return;
    }

    let repo = repo_of(dir).unwrap_or_else(|| repo.to_path_buf());
    let repo = repo.as_path();

    teardown(worktree, out, warn);

    if !stash_changes(worktree, out, warn, danger) {
        return;
    }

    if let Some(thread) = &worktree.thread {
        let ok = delete_thread(&thread.id);
        let short: String = thread.id.chars().take(12).collect();

        out.push(Line::raw(format!(
            "  thread {short}: {}",
            if ok { "deleted" } else { "delete failed" }
        )));
        let _ = std::fs::remove_file(logs.join(format!("host-{}.log", thread.id)));
    }

    let up = unpushed(&worktree.branch, dir);

    if worktree.branch == "(detached)" && up > 0 {
        out.push(Line::styled(
            format!(
                "  skip: detached HEAD with {}, a delete loses them",
                crate::domain::naming::counted(up, "unpushed commit")
            ),
            danger,
        ));
        return;
    }

    if let Err(error) = drop_worktree(repo, dir) {
        out.push(Line::styled(format!("  worktree: {error}"), danger));
        return;
    }

    out.push(Line::raw("  worktree removed"));

    if worktree.branch == "(detached)" {
        return;
    }

    // the worktree's own repo (can differ from the repo codehead runs in)

    // the teardown script (docker down, test DB …) before the worktree goes

    remove_branch(repo, &worktree.branch, up, out, warn, danger);
}

fn teardown(worktree: &Worktree, out: &mut Vec<Line<'static>>, warn: Style) {
    if let Some(thread) = &worktree.thread
        && let Some(style) = store::load(&thread.id)
        && let Some((label, ok, output)) = crate::infra::worktree_setup::run_teardown(&style)
    {
        let style = if ok { theme::muted() } else { warn };

        out.push(Line::styled(
            format!("  {label}: {}", if ok { "ran" } else { "failed" }),
            style,
        ));

        if !ok {
            out.extend(
                output
                    .lines()
                    .rev()
                    .take(3)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .map(|line| Line::styled(format!("    {line}"), theme::muted())),
            );
        }
    }
}

fn stash_changes(worktree: &Worktree, out: &mut Vec<Line<'static>>, warn: Style, danger: Style) -> bool {
    let dir = Path::new(&worktree.path);
    let n_dirty = crate::domain::landed::dirty_count(dir);

    if n_dirty > 0 {
        let msg = format!("codehead: {} before worktree removal", worktree.branch);
        let (ok, _, err) = git(dir, &["stash", "push", "--include-untracked", "-m", &msg]);

        if !ok {
            out.push(Line::styled(format!("  skip: stash failed: {err}"), danger));
            return false;
        }

        out.push(Line::styled(
            format!("  {n_dirty} uncommitted files stashed: \"{msg}\""),
            warn,
        ));
    }

    true
}

fn delete_in_place(worktree: &Worktree, out: &mut Vec<Line<'static>>) {
    if let Some(thread) = &worktree.thread {
        let ok = delete_thread(&thread.id);

        out.push(Line::raw(format!(
            "  thread {}: {} · dir kept (in place)",
            thread.id.chars().take(12).collect::<String>(),
            if ok { "deleted" } else { "delete failed" }
        )));
    }
}

fn remove_branch(repo: &Path, branch: &str, up: usize, out: &mut Vec<Line<'static>>, warn: Style, danger: Style) {
    if up > 0 {
        out.push(Line::styled(
            format!(
                "  branch kept: {}",
                crate::domain::naming::counted(up, "unpushed commit")
            ),
            warn,
        ));
    } else {
        let (ok, _, err) = git(repo, &["branch", "-D", branch]);

        out.push(if ok {
            Line::raw("  branch deleted")
        } else {
            Line::styled(format!("  branch: {err}"), danger)
        });
    }
}
