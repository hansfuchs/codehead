use super::{
    AutoAll, Changes, HashSet, Path, PrSrc, View, classifier, comment_state, commits, evidence, filter_state, layout,
    modal_state, operation_state, pull_request, read_marks, reviewer, scm, selection_state, stash_state,
};

impl View {
    /// The changes of pull request PR (DIR: a checkout of its repo, else any dir).
    pub(crate) fn for_pr(pr: &crate::infra::gh::PrRef, dir: &Path) -> View {
        let mut view = View::new(&format!("pr~{}", pr.key().replace('/', "~")), dir);

        view.pr_src = Some(PrSrc {
            pr: pr.clone(),
            ..Default::default()
        });
        view
    }

    /// PR mode: the pull request's base, commits, threads. The commit picker keeps its pick while it is still there.
    pub(crate) fn set_pr(&mut self, pr: &crate::infra::gh::Pr) {
        let Some(src) = self.pr_src.as_mut() else { return };
        let threads: Vec<crate::infra::gh::Thread> = pr
            .threads
            .iter()
            .filter(|thread| thread.path.is_some())
            .cloned()
            .collect();
        let changed = src.threads != threads;

        src.base.clone_from(&pr.base);
        src.commits.clone_from(&pr.commits);
        src.threads = threads;

        let mut unpicked = false;

        if src
            .commit
            .as_ref()
            .is_some_and(|picked| !pr.commits.iter().any(|commit| &commit.oid == picked))
        {
            src.commit = None;
            unpicked = true;
        }

        let pushed = !src.head.is_empty() && src.head != pr.head_oid;

        src.head.clone_from(&pr.head_oid);

        if changed {
            self.layout.built = None;
        }

        if pushed || unpicked {
            // a read on its way has the old head's diff
            self.loading = None;
            self.refresh(true);
        }
    }

    /// Tests: the cursor on file I's box.
    #[cfg(test)]
    pub(crate) fn jump_to_file(&mut self, i: usize) {
        self.jump_file(i);
    }

    /// PR mode: show COMMIT's diff (None: all), read now.
    pub(crate) fn pick_commit(&mut self, commit: Option<String>) {
        if let Some(src) = self.pr_src.as_mut()
            && src.commit != commit
        {
            src.commit = commit;
            self.loading = None;
            self.refresh(true);
        }
    }

    /// The checkout the view reads.
    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    /// Tests: when the last git read came in.
    #[cfg(test)]
    pub(crate) fn last_read(&self) -> Option<std::time::Instant> {
        self.loaded
    }

    /// Tests: the data version (up with each read whose new diffs dissolve in).
    #[cfg(test)]
    pub(crate) fn data_version(&self) -> u64 {
        self.layout.version
    }

    pub(crate) fn new(id: &str, dir: &Path) -> View {
        View {
            operation_state: operation_state::OperationState::new(),
            pull_request: pull_request::PullRequest::new(),
            reviewer: reviewer::Reviewer::new(id),
            evidence: evidence::Evidence::default(),
            comment_state: comment_state::CommentState::new(id),
            stash_state: stash_state::StashState::new(id),
            modal_state: modal_state::ModalState::new(),
            selection_state: selection_state::SelectionState::new(),
            filter_state: filter_state::FilterState::new(),
            classifier: classifier::Classification::new(id),
            layout: layout::Layout::new(),
            id: id.to_string(),
            dir: dir.to_path_buf(),
            topics: crate::infra::bus::subscribe(),
            _shown: crate::infra::watch::show(dir),
            git: crate::infra::watch::git_dirs(dir).map(|(top, common, own)| {
                (
                    crate::infra::watch::canon(&top),
                    crate::infra::watch::canon(&common),
                    crate::infra::watch::canon(&own),
                )
            }),
            stale: false,
            changes: Changes::default(),
            marks: read_marks(id),
            toggled: HashSet::new(),
            side: None,
            at: 0,
            top: 0,
            loading: None,
            loaded: None,
            error: None,
            pending_cursor: None,
            scm: scm::Panel::new(),
            del: None,
            del_prev: None,
            pushing: Vec::new(),
            pushing_at: None,
            push_by: None,
            push_hold: false,
            #[cfg(test)]
            branch_override: None,
            pr_src: None,
            commit_src: None,
            peek: None,
            agents: Vec::new(),
            members: Vec::new(),
            all: false,
            auto_all: AutoAll::Off,
            marks_id: id.to_string(),
        }
    }

    /// The read-only view of COMMIT of DIR's branch (the review box of the panel's commit).
    pub(crate) fn for_commit(dir: &Path, commit: &commits::Commit) -> View {
        let mut view = View::new(&format!("commit~{}", commit.short), dir);

        view.marks.clear();
        view.comment_state.comments.clear();
        view.stash_state.stash.clear();
        view.reviewer.review = None;
        view.reviewer.runner = None;
        view.classifier.classifier = None;
        view.classifier.rank = None;
        view.scm.shown = false;
        view.commit_src = Some(commit.clone());

        view
    }

    /// The review shows the commit HASH of the branch, read only (a link of the chat).
    pub(crate) fn show_commit(&mut self, hash: &str) {
        let commit = commits::Commit {
            oid: hash.to_string(),
            short: hash.chars().take(7).collect(),
            ..Default::default()
        };
        let mut peek = View::for_commit(&self.dir, &commit);

        peek.refresh(true);
        self.peek = Some(Box::new(peek));
        self.scm.focus = false;
    }

    /// The branch's changes against its merge-base: thread ID's comments, its own reviewed marks, 0 git steps.
    pub(crate) fn for_branch(id: &str, dir: &Path) -> View {
        let mut view = View::new(id, dir);

        view.all = true;
        view.marks_id = format!("{id}~all");
        view.marks = read_marks(&view.marks_id);
        view.stash_state.stash.clear();
        view.reviewer.review = None;
        view.reviewer.runner = None;
        view.classifier.classifier = None;
        view.classifier.rank = None;
        view.scm.shown = false;

        view
    }

    /// The commit the review shows now (enter on a commit in the panel).
    pub(crate) fn peeked(&self) -> Option<&str> {
        self.peek
            .as_ref()
            .and_then(|peek| peek.commit_src.as_ref())
            .map(|commit| commit.oid.as_str())
    }
}
