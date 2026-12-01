//! Under the thread view's prompt: where the thread works. 1 entry per checkout of the thread
//! (its work dir 1st, then the dirs agents edited in): the repo, the branch now checked out
//! (read from `.git/HEAD`, 0 git call), a linked worktree or the repo's main checkout.

use std::path::{Path, PathBuf};

use ratatui::text::Span;
use unicode_width::UnicodeWidthStr;

use crate::engine::store;
use crate::ui::theme;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Spot {
    /// The repo's name (its main checkout's dir); 0 repo: the dir's name.
    pub repo: String,
    /// The branch checked out (detached: `@` + short commit); 0 repo: None.
    pub branch: Option<String>,
    /// A linked worktree (`.git` is a file), not the main checkout.
    pub worktree: bool,
}

/// The git dir of DIR's checkout: (its top dir, the git dir, a linked worktree).
fn git_dir(dir: &Path) -> Option<(PathBuf, PathBuf, bool)> {
    for top in dir.ancestors().filter(|ancestor| !ancestor.as_os_str().is_empty()) {
        let dot_git = top.join(".git");

        if dot_git.is_dir() {
            return Some((top.to_path_buf(), dot_git, false));
        }

        if dot_git.is_file() {
            let text = std::fs::read_to_string(&dot_git).ok()?;
            let gitdir = PathBuf::from(text.trim().strip_prefix("gitdir:")?.trim());

            return Some((top.to_path_buf(), resolve_git_dir(top, gitdir), true));
        }
    }

    None
}

/// The branch of HEAD in `GIT_DIR` (detached: `@` + 7 chars of the commit).
fn head(git_dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let head = text.trim();

    match head.strip_prefix("ref:") {
        Some(reference) => Some(reference.trim().trim_start_matches("refs/heads/").to_string()),
        None => Some(format!("@{}", head.get(..7).unwrap_or(head))),
    }
}

/// The top dir of DIR's checkout (a linked worktree: its own top); 0 git: DIR.
pub(crate) fn top(dir: &Path) -> PathBuf {
    git_dir(dir).map_or_else(|| dir.to_path_buf(), |(top, _, _)| top)
}

/// The spot of DIR (BRANCH: the stored one, for a dir without git data).
pub(crate) fn spot(dir: &Path, branch: Option<String>) -> Spot {
    let name = |path: &Path| {
        path.file_name().map_or_else(
            || path.display().to_string(),
            |file_name| file_name.to_string_lossy().into_owned(),
        )
    };

    match git_dir(dir) {
        Some((_, gitdir, worktree)) => {
            let repo = crate::domain::threads::repo_root(dir).unwrap_or_else(|| dir.to_path_buf());

            Spot {
                repo: name(&repo),
                branch: head(&gitdir).or(branch),
                worktree,
            }
        }
        None => Spot {
            repo: name(dir),
            branch: None,
            worktree: false,
        },
    }
}

/// The spots of thread ID (dirs gone from disk: left out).
pub(crate) fn of_thread(id: &str) -> Vec<Spot> {
    let Some(thread) = store::load(id) else {
        return Vec::new();
    };

    thread
        .all_checkouts()
        .into_iter()
        .filter(|checkout| Path::new(&checkout.dir).is_dir())
        .map(|checkout| spot(Path::new(&checkout.dir), checkout.branch))
        .collect()
}

/// `codehead ⎇ task/x (worktree), site ⎇ main`, in WIDTH columns. Too wide: shorter in steps,
/// never cut mid-word: 0 `(worktree)`, the last checkouts as `+n`, then the branch with `…`.
pub(crate) fn spans(spots: &[Spot], width: usize) -> Vec<Span<'static>> {
    if spots.is_empty() {
        return Vec::new();
    }

    let steps = std::iter::once((spots.len(), true)).chain((1..=spots.len()).rev().map(|shown| (shown, false)));

    for (shown, worktree) in steps {
        let row = entries(spots, shown, worktree);

        if columns(&row) <= width {
            return row;
        }
    }

    let over = columns(&entries(spots, 1, false)) - width;
    let mut short = spots.to_vec();

    short[0].branch = short[0].branch.take().map(|branch| {
        let keep = UnicodeWidthStr::width(branch.as_str()).saturating_sub(over).max(2);

        crate::ui::thread_card::fit(&branch, keep)
    });

    entries(&short, 1, false)
}

/// The 1st SHOWN of SPOTS (the others: `+n`). WORKTREE: with the `(worktree)` mark.
fn entries(spots: &[Spot], shown: usize, worktree: bool) -> Vec<Span<'static>> {
    let mut spans = Vec::new();

    for (i, spot) in spots.iter().take(shown).enumerate() {
        if i > 0 {
            spans.push(Span::styled(", ", theme::muted()));
        }

        spans.push(Span::styled(spot.repo.clone(), theme::text()));

        if let Some(branch) = &spot.branch {
            spans.push(Span::styled(" ⎇ ", theme::muted()));
            spans.push(Span::styled(branch.clone(), theme::fg(theme::pal().info())));
        }

        if spot.worktree && worktree {
            spans.push(Span::styled(" (worktree)", theme::muted()));
        }
    }

    if shown < spots.len() {
        spans.push(Span::styled(format!(", +{}", spots.len() - shown), theme::muted()));
    }

    spans
}

fn columns(spans: &[Span<'_>]) -> usize {
    spans
        .iter()
        .map(|span| UnicodeWidthStr::width(span.content.as_ref()))
        .sum()
}

#[cfg(test)]
#[path = "thread_view_workspot_tests.rs"]
mod tests;

fn resolve_git_dir(top: &Path, gitdir: PathBuf) -> PathBuf {
    if gitdir.is_relative() { top.join(gitdir) } else { gitdir }
}
