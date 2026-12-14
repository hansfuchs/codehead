//! The sandbox access panel: what the agents of 1 thread read and write outside its checkouts.
//! The owner's only: the new-task form opens it for the task, the thread view and the thread
//! list's edit form for a thread (applies at each agent's next turn). A template row, a row per known repo and per path with
//! a rule, a row to add a path. Keys: ↑↓ move · space / → next level · ← back · d default ·
//! r the repo's default (every thread of the repo starts with it) · enter save · esc cancel.

mod draw;
mod key;

use std::path::{Path, PathBuf};

use ratatui::layout::Rect;

use crate::domain::sandbox_access::{Access, Level, Template};
use crate::ui::textarea::TextArea;

/// What the screen does after a key / click.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Pick {
    Stay,
    /// Esc: 0 change.
    Close,
    /// Enter: the thread's own access.
    Save(Access),
}

pub(crate) struct Panel {
    /// The box title: the thread's title, or "new task".
    title: String,
    /// The owner's defaults of the settings.
    settings: Access,
    /// The thread's repo and its own default (`r` saves it).
    repo: Option<PathBuf>,
    repo_own: Access,
    /// The defaults under the thread: the settings', the repo's on top.
    defaults: Access,
    /// The thread's own access, as edited.
    own: Access,
    /// The thread's checkouts: write, always.
    fixed: Vec<PathBuf>,
    /// The path rows: known repos, paths with a rule.
    paths: Vec<PathBuf>,
    /// 0: the template row, then the path rows, then the add row.
    cursor: usize,
    adding: Option<TextArea>,
    error: Option<String>,
    /// What the last key did (`r`: the repo default saved).
    note: Option<String>,
    /// A thread of a space: the other spaces, hidden from its sandbox (true) or not, and their
    /// folders (`work: 1 folder`).
    other_spaces: Option<(bool, String)>,
    /// Click targets of the last draw: (row, cursor index).
    rows: Vec<(Rect, usize)>,
}

impl Panel {
    /// The panel of thread THREAD (None: a new task) with access OWN, its checkouts FIXED.
    pub(crate) fn open(title: &str, thread: Option<&str>, own: &Access, fixed: &[PathBuf]) -> Panel {
        let settings = crate::domain::sandbox_access::defaults(&crate::infra::config::sandbox());
        let repos = crate::engine::sandbox::other_repos(thread.unwrap_or_default());
        let repo = thread
            .and_then(crate::engine::store::load)
            .and_then(|record| crate::domain::threads::repo_of_thread_store(&record))
            .or_else(|| fixed.first().and_then(|dir| crate::domain::threads::repo_root(dir)));
        let mut panel = Panel::with(title, settings, own.clone(), fixed.to_vec(), repos);

        if let Some(repo) = repo {
            panel.repo_own = crate::domain::sandbox_access::repo_default(&repo);
            panel.defaults = crate::domain::sandbox_access::effective(&panel.settings, &panel.repo_own);
            panel.repo = Some(repo);
            let rows = std::mem::take(&mut panel.paths);

            panel.paths = path_rows(&panel, rows);
        }

        panel
    }

    /// The panel with DEFAULTS, the known REPOS (tests: 0 settings, 0 store).
    pub(crate) fn with(title: &str, defaults: Access, own: Access, fixed: Vec<PathBuf>, repos: Vec<PathBuf>) -> Panel {
        let mut panel = Panel {
            title: title.to_string(),
            settings: defaults.clone(),
            repo: None,
            repo_own: Access::default(),
            defaults,
            own,
            fixed,
            paths: Vec::new(),
            cursor: 0,
            adding: None,
            error: None,
            note: None,
            other_spaces: None,
            rows: Vec::new(),
        };

        panel.paths = path_rows(&panel, repos);
        panel
    }

    /// The row `other spaces` of a thread of SPACE among SPACES: HIDDEN, the thread's sandbox is
    /// on. 0 space, 0 other space: 0 row.
    pub(crate) fn with_spaces(
        mut self,
        space: Option<&str>,
        spaces: &[crate::domain::spaces::Space],
        hidden: bool,
    ) -> Panel {
        let others: Vec<String> = spaces
            .iter()
            .filter(|other| space.is_some_and(|own| own != other.id))
            .map(folders)
            .collect();

        self.other_spaces = (!others.is_empty()).then(|| (hidden, others.join(" · ")));
        self
    }

    /// The access that applies: the defaults, the thread's own on top.
    fn applied(&self) -> Access {
        crate::domain::sandbox_access::effective(&self.defaults, &self.own)
    }

    fn template(&self) -> Template {
        self.applied().template()
    }

    /// PATH's level, and where it comes from: "this thread", "repo default", "settings" or
    /// "template".
    fn level_of(&self, path: &Path) -> (Level, &'static str) {
        let level = self.applied().level(path);

        if self.own.rule(path).is_some() {
            (level, "this thread")
        } else if self.repo_own.rule(path).is_some() {
            (level, "repo default")
        } else if self.settings.rule(path).is_some() {
            (level, "settings")
        } else {
            (level, "template")
        }
    }

    fn add_row(&self) -> usize {
        self.paths.len() + 1
    }
}

/// The path rows: the known repos outside the thread's checkouts, + every path with a rule.
fn path_rows(panel: &Panel, repos: Vec<PathBuf>) -> Vec<PathBuf> {
    let fixed = &panel.fixed;
    let mut paths: Vec<PathBuf> = repos
        .into_iter()
        .filter(|repo| !fixed.iter().any(|dir| dir.starts_with(repo) || repo.starts_with(dir)))
        .collect();

    for rule in panel.defaults.rules.iter().chain(&panel.own.rules) {
        if !paths.contains(&rule.path) {
            paths.push(rule.path.clone());
        }
    }

    paths.sort_by_key(|path| name_of(path).to_lowercase());
    paths.dedup();

    paths
}

/// The last component of PATH (a repo's name).
fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// The folders of another space: `personal: 1 folder`.
fn folders(other: &crate::domain::spaces::Space) -> String {
    let plural = if other.roots.len() == 1 { "" } else { "s" };

    format!("{}: {} folder{plural}", other.name, other.roots.len())
}

#[cfg(test)]
#[path = "access_panel_tests.rs"]
mod tests;
