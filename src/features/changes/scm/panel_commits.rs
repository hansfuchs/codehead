use super::{Act, Modal, Op, PRow, Then, View};
use std::fmt::Write as _;

impl View {
    /// The cursor to row I; a row of a running push takes 0 keys: past it in direction DOWN, else the other way.
    pub(super) fn move_to(&mut self, i: usize, down: bool) {
        let inert = |row: &PRow| matches!(row, PRow::Pushing(_) | PRow::PushingCommit(_));
        let rows = &self.scm.rows;

        if rows.get(i).is_none_or(|row| !inert(row)) {
            self.scm.at = i;
            return;
        }

        let fwd = (i..rows.len()).find(|&j| !inert(&rows[j]));
        let back = (0..i).rev().find(|&j| !inert(&rows[j]));

        if let Some(j) = if down { fwd.or(back) } else { back.or(fwd) } {
            self.scm.at = j;
        }
    }

    /// After a read: picks and the shown commit of commits that left the list go.
    pub(in crate::features::changes) fn sync_commits(&mut self) {
        let history = &self.changes.commits;

        self.scm
            .commit_picks
            .retain(|oid| history.find(oid).is_some_and(|commit| !commit.pushed));

        if let Some(oid) = self.peeked()
            && history.find(oid).is_none()
        {
            self.peek = None;
        }
    }

    /// The review shows commit I of the list (STAY: the keys stay on the panel).
    pub(super) fn open_commit(&mut self, i: usize, stay: bool) {
        let Some(commit) = self.changes.commits.list.get(i).cloned() else {
            return;
        };

        if self.peeked() != Some(commit.oid.as_str()) {
            let mut peek = View::for_commit(&self.dir, &commit);

            peek.refresh(true);
            self.peek = Some(Box::new(peek));
        }

        self.scm.focus = stay;
        self.sync_rows();
    }

    /// The review's cursor on file FI of the shown commit.
    pub(super) fn open_commit_file(&mut self, ci: usize, fi: usize) {
        self.open_commit(ci, true);

        if let Some(peek) = self.peek.as_mut() {
            peek.jump_file(fi);
        }
    }

    /// Builds the panel's rows again; the cursor stays on its commit or file, or on the commit if the file left.
    pub(super) fn sync_rows(&mut self) {
        let kept = self.row_here();

        self.scm.rows = self.panel_rows();
        self.back_on_row(kept);
    }

    /// The name of the cursor's row: take it before the data under the rows changes.
    pub(in crate::features::changes) fn row_here(&self) -> Option<String> {
        self.scm.rows.get(self.scm.at).and_then(|row| row_name(self, row))
    }

    /// Builds the rows of the new data; the cursor goes to the row named KEPT (a commit's file left: its commit).
    pub(in crate::features::changes) fn back_on_row(&mut self, kept: Option<String>) {
        // 0 drawn yet: the 1st draw builds them
        if self.scm.rows.is_empty() {
            return;
        }

        self.scm.rows = self.panel_rows();

        let to = kept.and_then(|name| row_near(self, &name).or_else(|| row_near(self, commit_of(&name)?)));

        // the cursor's commit went into a running push: the next row it can be on
        self.move_to(to.unwrap_or(self.scm.at), true);
    }

    /// The review shows the branch's changes against its base (STAY: the keys stay on the panel).
    pub(in crate::features::changes) fn open_all(&mut self, stay: bool) {
        if !self.peek.as_ref().is_some_and(|peek| peek.all) {
            let mut peek = View::for_branch(&self.id, &self.dir);

            peek.refresh(true);
            self.peek = Some(Box::new(peek));
        }

        self.scm.focus = stay;
    }

    /// u: the question, then the picked commits leave the history (their changes: uncommitted).
    pub(in crate::features::changes) fn ask_uncommit(&mut self) -> Act {
        ask_uncommit_view(self)
    }

    /// The uncommit runs (asked): the messages of the commits go to the commit message box.
    pub(in crate::features::changes) fn start_uncommit(&mut self, oids: Vec<String>, head: String) -> Act {
        start_uncommit_view(self, oids, head)
    }

    /// The newest picked unpushed commit, and how many unpushed commits a push up to it takes.
    pub(in crate::features::changes) fn push_pick(
        &self,
    ) -> Option<(&crate::features::changes::commits::Commit, usize)> {
        let log = &self.changes.commits;
        let unpushed: Vec<&crate::features::changes::commits::Commit> =
            log.list.iter().filter(|commit| !commit.pushed).collect();
        let newest = unpushed
            .iter()
            .position(|commit| self.scm.commit_picks.contains(&commit.oid))?;

        Some((unpushed[newest], unpushed.len() - newest))
    }

    /// The ship section's "push up to": the question lists every commit that goes.
    pub(in crate::features::changes) fn ask_push_to(&mut self) -> Act {
        if self.pushing() {
            return Act::Toast(crate::features::changes::PUSH_RUNS.into());
        }

        let Some((top, _)) = self.push_pick() else {
            return Act::Toast("0 commits picked".into());
        };

        let oid = top.oid.clone();

        ask_push(oid, self)
    }

    /// Asks, then pushes every unpushed commit to the upstream (with picks: up to the newest pick).
    pub(in crate::features::changes) fn ask_push_all(&mut self) -> Act {
        ask_push_all_view(self)
    }
}

/// The picked commits, else the cursor's commit: unpushed ones only (oids, list order).
fn commit_targets(view: &View) -> Vec<String> {
    let history = &view.changes.commits;
    let picked: Vec<String> = history
        .list
        .iter()
        .filter(|commit| !commit.pushed && view.scm.commit_picks.contains(&commit.oid))
        .map(|commit| commit.oid.clone())
        .collect();
    if !picked.is_empty() {
        return picked;
    }

    match view.scm.rows.get(view.scm.at) {
        Some(PRow::Commit(i)) => history
            .list
            .get(*i)
            .filter(|commit| !commit.pushed)
            .map_or_default(|commit| vec![commit.oid.clone()]),
        _ => Vec::new(),
    }
}

/// `abc1234 subject` per commit (oids), list order, at most 8 lines.
fn commit_lines(oids: &[String], view: &View) -> String {
    let history = &view.changes.commits;
    let mut lines: Vec<String> = history
        .list
        .iter()
        .filter(|commit| oids.contains(&commit.oid))
        .map(|commit| format!("{} {}", commit.short, commit.subject))
        .collect();

    if lines.len() > 8 {
        let count = lines.len() - 7;

        lines.truncate(7);
        lines.push(format!("… {count} more"));
    }

    lines.join("\n")
}

/// The question of a push up to unpushed commit OID: it lists every commit that goes.
fn ask_push(oid: String, view: &mut View) -> Act {
    if view.pushing() {
        return Act::Toast(crate::features::changes::PUSH_RUNS.into());
    }

    let history = &view.changes.commits;
    let unpushed: Vec<String> = history
        .list
        .iter()
        .filter(|commit| !commit.pushed)
        .map(|commit| commit.oid.clone())
        .collect();
    let newer = unpushed
        .iter()
        .position(|unpushed_oid| *unpushed_oid == oid)
        .unwrap_or(0);
    let going = unpushed[newer..].to_vec();
    let to = history.upstream.clone().unwrap_or_else(|| "origin".into());
    let count = going.len();

    let mut question = format!("push {count} commit{} to {to}?", if count == 1 { "" } else { "s" });

    // the newer unpushed commits (above the pick) stay local
    if newer > 0 {
        let _ = write!(question, " {newer} newer stay local");
    }

    question.push('\n');
    question.push_str(&commit_lines(&going, view));

    // the list stops at 50: older unpushed commits past it go too
    if history.more && history.list.last().is_some_and(|commit| !commit.pushed) {
        question.push_str("\n+ older unpushed commits (not listed)");
    }

    view.modal_state.modal = Some(Modal::Confirm {
        question,
        yes: false,
        then: Then::PushTo(oid),
    });

    Act::None
}

/// The row named NAME, the one nearest to the cursor.
fn row_near(view: &View, name: &str) -> Option<usize> {
    (0..view.scm.rows.len())
        .filter(|&i| row_name(view, &view.scm.rows[i]).as_deref() == Some(name))
        .min_by_key(|i| i.abs_diff(view.scm.at))
}

/// The name of the commit row above the commit file row NAME.
fn commit_of(name: &str) -> Option<&str> {
    name.strip_prefix("commit ")?;
    name.rsplit_once(' ').map(|(commit, _)| commit)
}

/// What ROW stands for, by its own name: row numbers and list indices move when the data does.
fn row_name(view: &View, row: &PRow) -> Option<String> {
    let commit = |ci: &usize| {
        view.changes
            .commits
            .list
            .get(*ci)
            .map(|commit| format!("commit {}", commit.oid))
    };

    match row {
        PRow::File(i, staged) => view
            .changes
            .files
            .get(*i)
            .map(|file| format!("file {staged} {}", file.path)),
        PRow::Comment(ci) => view
            .comment_state
            .comments
            .get(*ci)
            .map(|comment| format!("comment {}", comment.id)),
        PRow::Stash(si) => view
            .stash_state
            .stash
            .get(*si)
            .map(|entry| format!("stash {}", entry.id)),
        PRow::Commit(ci) => commit(ci),
        PRow::CommitFile(ci, fi) => commit(ci).map(|name| format!("{name} {fi}")),
        PRow::CommentFile(path, ..) => Some(format!("comments of {path}")),
        _ => row.label().map(|label| format!("{label:?}")),
    }
}

fn stopped_first(view: &View) -> Act {
    Act::Toast(format!(
        "a {} stopped: finish it first (ctrl+.)",
        view.changes.stopped_step()
    ))
}

fn ask_uncommit_view(view: &mut View) -> Act {
    if view.changes.stopped.is_some() {
        return stopped_first(view);
    }

    let oids = commit_targets(view);

    if oids.is_empty() {
        let pushed = matches!(view.scm.rows.get(view.scm.at), Some(PRow::Commit(i)) if view.changes.commits.list.get(*i).is_some_and(|commit| commit.pushed));

        return Act::Toast(if pushed {
            "pushed: 0 uncommit".into()
        } else {
            "0 commits · space on a commit: pick it".into()
        });
    }

    let count = oids.len();
    let question = format!(
        "uncommit {count} commit{}? files stay, changes become uncommitted\n{}",
        if count == 1 { "" } else { "s" },
        commit_lines(&oids, view)
    );

    view.modal_state.modal = Some(Modal::Confirm {
        question,
        yes: false,
        then: Then::Uncommit(oids, view.changes.commits.head.clone()),
    });

    Act::None
}

fn start_uncommit_view(view: &mut View, oids: Vec<String>, head: String) -> Act {
    let history = &view.changes.commits;

    // oldest first, as they were made
    let msgs: Vec<String> = history
        .list
        .iter()
        .rev()
        .filter(|commit| oids.contains(&commit.oid))
        .map(|commit| commit.body.clone())
        .collect();
    let op = Op::Uncommit {
        thread: view.id.clone(),
        head,
        picks: oids,
    };
    let (started, act) = view.try_op(op);

    if started {
        view.operation_state.prefill = Some(msgs.join("\n\n"));
        view.scm.commit_picks.clear();
    }

    act
}

fn ask_push_all_view(view: &mut View) -> Act {
    if view.pushing() {
        return Act::Toast(crate::features::changes::PUSH_RUNS.into());
    }

    if view.pr_src.is_some() || view.commit_src.is_some() || view.all {
        return view.start_op(Op::Push);
    }

    if view.changes.stopped.is_some() {
        return stopped_first(view);
    }

    let history = &view.changes.commits;
    if history.remote_only > 0 {
        return Act::Toast(format!(
            "↓{} on the remote: fetch + rebase first (ctrl+.)",
            history.remote_only
        ));
    }

    if let Some((top, _)) = view.push_pick() {
        let oid = top.oid.clone();

        return ask_push(oid, view);
    }

    match history.list.iter().find(|commit| !commit.pushed) {
        Some(commit) => {
            let oid = commit.oid.clone();

            ask_push(oid, view)
        }
        None => Act::Toast("0 unpushed commits".into()),
    }
}
