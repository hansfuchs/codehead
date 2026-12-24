use super::{Instant, Merge, Pr, Res, associate};

impl Merge {
    pub(super) fn read_assoc(&mut self) {
        let Some(sources) = self.sources.clone() else { return };

        if !self.budget() {
            return;
        }

        self.assoc_busy = true;
        self.assoc_at = Some(Instant::now());

        self.spawn(move || {
            let (prs, error) = associate(&sources);

            Res::Prs(prs, error)
        });
    }

    /// The message to update the branch of P (behind: a merge; conflicts: a smart resolve).
    pub(super) fn update_prompt(&self, pr: &Pr) -> String {
        let dir = self
            .dirs
            .get(&pr.pr.repo)
            .map_or_default(|checkout| format!(" The checkout: `{}`.", checkout.display()));

        if pr.conflicts() {
            format!(
                "The branch `{}` of pull request {} has conflicts with `{}`.{dir} Fetch, merge `origin/{}` into the branch (0 rebase, 0 force push) and resolve every conflict: keep the intent of both sides; read the commits on both sides where it is unclear. Build and run the tests, commit the merge, push. Then list each conflict and how you resolved it.",
                pr.head, pr.url, pr.base, pr.base
            )
        } else {
            format!(
                "Update the branch `{}` of pull request {} with `{}`.{dir} Fetch, merge `origin/{}` into it (0 rebase, 0 force push), push. 0 conflicts expected: if there are any, stop and tell me.",
                pr.head, pr.url, pr.base, pr.base
            )
        }
    }
}
