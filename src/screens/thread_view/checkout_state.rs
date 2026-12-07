use super::{Instant, PathBuf};
use crate::domain::landed::Land;

pub(super) struct CheckoutState {
    /// The thread's checkouts (its work dir 1st), the one the changes view shows.
    pub(super) checkouts: Vec<PathBuf>,
    pub(super) checkout: usize,
    /// The owner picked the checkout (a tab, ctrl+w): it stays; else the view follows the
    /// thread's newest worktree.
    pub(super) checkout_picked: bool,
    /// The repo tabs on top of the changes view (←→, a click): 1 per repo.
    pub(super) checkout_tabs: crate::ui::tab_group::TabGroup,
    /// The branch tabs under the repo tabs: 1 per checkout of the picked repo with work left
    /// (1 branch: its tab, to show the branch).
    pub(super) branch_tabs: crate::ui::tab_group::TabGroup,
    /// The repo / branch tabs have the keys (↑ from the diff's top, a click): ←→ pick.
    pub(super) repo_focus: bool,
    /// With `repo_focus`: the branch tabs have the keys (else the repo tabs).
    pub(super) branch_focus: bool,
    /// Per checkout: the name of its repo, its branch.
    pub(super) checkout_repos: Vec<String>,
    pub(super) checkout_branches: Vec<String>,
    /// Per checkout: its landed state (None: 0 pass read it yet).
    pub(super) checkout_lands: Vec<Option<Land>>,
    /// Under the prompt: the repos, branches, worktrees the thread works in (read again every 3 s).
    pub(super) spots: Vec<crate::screens::thread_view::workspot::Spot>,
    pub(super) spots_at: Option<Instant>,
}

impl CheckoutState {
    pub(super) fn new() -> Self {
        Self {
            checkouts: Vec::new(),
            checkout: 0,
            checkout_picked: false,
            checkout_tabs: crate::ui::tab_group::TabGroup::default(),
            branch_tabs: crate::ui::tab_group::TabGroup::default(),
            repo_focus: false,
            branch_focus: false,
            checkout_repos: Vec::new(),
            checkout_branches: Vec::new(),
            checkout_lands: Vec::new(),
            spots: Vec::new(),
            spots_at: None,
        }
    }

    /// The repos of the checkouts, 1st seen 1st.
    pub(super) fn repos(&self) -> Vec<String> {
        let mut seen = std::collections::HashSet::new();
        let mut repos = self.checkout_repos.clone();

        repos.retain(|repo| seen.insert(repo.clone()));
        repos
    }

    /// The index of the picked checkout's repo in `repos`.
    pub(super) fn repo(&self) -> usize {
        let Some(name) = self.checkout_repos.get(self.checkout) else {
            return 0;
        };

        self.repos().iter().position(|repo| repo == name).unwrap_or(0)
    }

    /// The checkouts of REPO the branch tabs show: work left (or 0 pass read it yet), the
    /// picked one; none of them: the 1st checkout of REPO.
    pub(super) fn shown(&self, repo: &str) -> Vec<usize> {
        let of_repo: Vec<usize> = (0..self.checkout_repos.len())
            .filter(|&i| self.checkout_repos[i] == repo)
            .collect();

        let shown: Vec<usize> = of_repo
            .iter()
            .copied()
            .filter(|&i| {
                i == self.checkout
                    || self
                        .checkout_lands
                        .get(i)
                        .is_none_or(|land| land.as_ref().is_none_or(Land::open))
            })
            .collect();

        if shown.is_empty() {
            return of_repo.into_iter().take(1).collect();
        }

        shown
    }

    /// The checkouts of the picked repo the branch tabs show.
    pub(super) fn shown_branches(&self) -> Vec<usize> {
        self.repos()
            .get(self.repo())
            .map_or_else(Vec::new, |repo| self.shown(repo))
    }

    /// The branch tabs show: always, with 1 branch too, so the owner sees which branch the
    /// changes view reads.
    pub(super) fn branch_row(&self) -> bool {
        !self.shown_branches().is_empty()
    }

    /// The branch tabs take the keys: the picked repo has 2+ branches with work left.
    pub(super) fn branch_pick(&self) -> bool {
        self.shown_branches().len() > 1
    }

    /// The repo tabs: its name, the count of its branches when 2+ (`platform 2`).
    pub(super) fn repo_labels(&self) -> Vec<String> {
        self.repos()
            .into_iter()
            .map(|repo| match self.shown(&repo).len() {
                count if count > 1 => format!("{repo} {count}"),
                _ => repo,
            })
            .collect()
    }

    /// The branch tabs of the picked repo: the branch, its dirty count (`feat 16`).
    pub(super) fn branch_labels(&self) -> Vec<String> {
        self.shown_branches()
            .into_iter()
            .map(|i| {
                let branch = self.checkout_branches.get(i).cloned().unwrap_or_default();

                match self.checkout_lands.get(i) {
                    Some(Some(Land::Dirty(count))) => format!("{branch} {count}"),
                    _ => branch,
                }
            })
            .collect()
    }

    /// The checkout to show for repo tab I: the picked one when in that repo, else its 1st
    /// branch with work left.
    pub(super) fn checkout_of_repo(&self, i: usize) -> Option<usize> {
        if i == self.repo() {
            return Some(self.checkout);
        }

        self.shown(self.repos().get(i)?).first().copied()
    }
}
