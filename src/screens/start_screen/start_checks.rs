//! What git says about the next start, read off the UI thread: local changes a branch switch
//! would overwrite, and changes an earlier start stashed on the branch that is checked out.

use std::path::{Path, PathBuf};

use super::{App, Screen, Target, start::stash_prefix};
use crate::infra::{git, git_stash};

/// The main checkout, its branch, the branch the start switches it to.
pub(super) type CheckKey = (PathBuf, String, Option<String>);

#[derive(Default)]
pub(super) struct Checked {
    /// The files with local changes (only read for a switch).
    pub(super) dirty: Vec<String>,
    /// The ones of them the switch would overwrite.
    pub(super) blocked: Vec<String>,
    /// The newest stash of an earlier start on this branch: its commit, its files.
    pub(super) waiting: Option<(String, Vec<String>)>,
}

impl App {
    /// The last check, while it is about this start.
    pub(super) fn start_checked(&self) -> Option<&Checked> {
        let (key, checked) = self.compose.start.checked.as_ref()?;

        (Some(key) == self.check_key().as_ref()).then_some(checked)
    }

    fn check_key(&self) -> Option<CheckKey> {
        let repo = self.cfg.repo.clone().filter(|_| self.clone_first().is_none())?;

        let switch = match self.target() {
            Ok(Target::Checkout {
                branch, switch: true, ..
            }) if !self.repository.checkouts.contains_key(&branch) => Some(branch),
            _ => None,
        };

        Some((repo, self.repository.repo_branch.clone(), switch))
    }

    /// The finished checks in, the next one out (max. 1 per 5 s). True: news.
    pub(super) fn poll_start_checks(&mut self) -> bool {
        let start = &mut self.compose.start;
        let mut news = false;

        for (key, checked) in start.checks.poll() {
            // the cause of the failed start is gone: so is its line
            start.failed = start
                .failed
                .take()
                .filter(|failed| key.2.is_none() || failed.holds(&checked.dirty));

            start.checked = Some((key, checked));
            news = true;
        }

        if self.compose.screen == Screen::Compose
            && !self.cfg.copy_mode
            && let Some(key) = self.check_key()
        {
            let (repo, branch, switch) = key.clone();

            self.compose
                .start
                .checks
                .request(key, move || check(&repo, &branch, switch.as_deref()));
        }

        news
    }
}

fn check(repo: &Path, branch: &str, switch: Option<&str>) -> Checked {
    let ours = format!(": {}", stash_prefix(branch));

    let waiting = git_stash::stashes(repo)
        .into_iter()
        .flatten()
        .find(|(_, name)| name.contains(&ours))
        .map(|(commit, _)| {
            let files = git_stash::files(repo, &commit);

            (commit, files)
        });

    let Some(switch) = switch else {
        return Checked {
            waiting,
            ..Checked::default()
        };
    };

    let names = |args: &[&str]| -> Vec<String> {
        git::stdout(repo, args).map_or_default(|out| out.split_terminator('\0').map(String::from).collect())
    };

    let dirty: Vec<String> = names(&["status", "--porcelain", "--no-renames", "--untracked-files=all", "-z"])
        .iter()
        .filter_map(|entry| entry.get(3..).map(String::from))
        .collect();
    let differs = names(&["diff", "--name-only", "--no-renames", "-z", "HEAD", switch, "--"]);
    let blocked = dirty.iter().filter(|file| differs.contains(file)).cloned().collect();

    Checked {
        dirty,
        blocked,
        waiting,
    }
}
