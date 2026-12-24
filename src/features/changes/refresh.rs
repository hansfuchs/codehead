use super::{
    AutoAll, Cat, Changes, Comment, FileDiff, HashMap, HashSet, Instant, SIDE_MIN, View, comments_stamp, committed,
    give_ids, load_commit, load_from, load_pr, merge_comments, read_comments, resolve_committed, stash,
    update_comments,
};
use crate::infra::bus::{Git, Topic};

impl View {
    /// Reads a changed stash file again and asks the agents of new entries for a name. NOW: read in any case.
    pub(super) fn sync_stash(&mut self, now: bool) -> bool {
        let kept = self.row_here();
        let changed = sync_stash_view(self, now);

        if changed {
            self.back_on_row(kept);
        }

        changed
    }

    /// Merges the view's comment changes into their file, which agents may have written since the view's read.
    pub(super) fn save_comments(&mut self) {
        let kept = self.row_here();
        let (base, mine) = (
            std::mem::take(&mut self.comment_state.comments_base),
            std::mem::take(&mut self.comment_state.comments),
        );

        let merged = update_comments(&self.id, |all| {
            *all = merge_comments(&base, &mine, std::mem::take(all));
            give_ids(all);
            all.clone()
        });

        self.comment_state.comments_base = merged.clone();
        self.comment_state.comments = merged;
        self.comment_state.comments_at = comments_stamp(&self.id);
        self.back_on_row(kept);
    }

    /// The comments file changed (an agent wrote comments): read it again.
    pub(super) fn sync_comments(&mut self) {
        let at = comments_stamp(&self.id);
        if at == self.comment_state.comments_at {
            return;
        }

        self.comment_state.comments_at = at;
        let comments = read_comments(&self.id);

        self.comment_state.comments_base.clone_from(&comments);

        if comments != self.comment_state.comments {
            let kept = self.row_here();

            self.comment_state.comments = comments;
            self.layout.built = None;
            self.back_on_row(kept);
        }
    }

    /// Staged files exist (a commit can start).
    pub(crate) fn has_staged(&self) -> bool {
        !self.changes.staged.is_empty()
    }

    /// A bus topic since the last call touches this checkout (another worktree's HEAD or index does not).
    pub(super) fn git_changed(&mut self) -> bool {
        git_changed_view(self)
    }

    /// Reads git in the background. NOW: even if a read happened; else only the 1st read, bus topics do the rest.
    pub(crate) fn refresh(&mut self, now: bool) {
        refresh_view(self, now);
    }

    /// A finished read applies. True: something changed.
    pub(crate) fn poll(&mut self) -> bool {
        // the ledger file moved (the host's checks ended): its row and file markers
        let ledger = self.evidence.refresh(&self.id);

        if ledger {
            self.layout.built = None;
        }

        // all changes stayed open for the text in it (`auto_all`): it closes once the owner is done
        let late = self.auto_all == AutoAll::Shown && !self.changes.files.is_empty() && auto_all(self);

        poll_view(self) || ledger || late
    }

    pub(crate) fn is_reviewed(&self, file: &FileDiff) -> bool {
        self.marks.get(&file.path) == Some(&file.hash)
    }

    /// Hunk I of FILE reviewed: its own mark, or the whole file's.
    pub(crate) fn hunk_reviewed(&self, file: &FileDiff, i: usize) -> bool {
        self.is_reviewed(file) || self.marks.contains_key(&super::hunk_mark(file, i).0)
    }

    /// Reviewed boxes / all boxes.
    pub(crate) fn progress(&self) -> (usize, usize) {
        (
            self.changes.files.iter().filter(|file| self.is_reviewed(file)).count(),
            self.changes.files.len(),
        )
    }

    pub(super) fn folded(&self, file: &FileDiff) -> bool {
        let default = self.is_reviewed(file) || file.cat == Cat::Generated || file.binary;

        default != self.toggled.contains(&file.path)
    }

    pub(super) fn side_by_side(&self, width: u16) -> bool {
        self.side.unwrap_or(width >= SIDE_MIN)
    }
}

/// Shows "all changes" by itself while 0 changes are uncommitted; closed, it stays closed until the next clean state.
fn auto_all(view: &mut View) -> bool {
    if view.all || view.commit_src.is_some() || view.pr_src.is_some() {
        return false;
    }

    let clean = view.changes.files.is_empty() && !view.changes.commits.list.is_empty();
    let shown = view.peek.as_ref().is_some_and(|peek| peek.all);

    match (view.auto_all, clean) {
        (AutoAll::Off, true) if view.peek.is_none() => {
            view.open_all(view.scm.focus);
            view.auto_all = AutoAll::Shown;
            true
        }
        (AutoAll::Shown, true) if view.peek.is_none() => {
            view.auto_all = AutoAll::Closed;
            false
        }
        (AutoAll::Shown, false) if shown && view.peek.as_ref().is_some_and(|peek| peek.typing()) => false,
        (AutoAll::Shown, false) if shown => {
            view.peek = None;
            view.auto_all = AutoAll::Off;
            true
        }
        (_, false) => {
            view.auto_all = AutoAll::Off;
            false
        }
        _ => false,
    }
}

/// A file's diff and where its hunks sit: a commit above it moves the lines, its text stays.
fn shape(file: &FileDiff) -> (u64, Vec<(u32, u32)>) {
    (file.hash, file.hunks.iter().map(|hunk| (hunk.old, hunk.new)).collect())
}

fn apply_read(mut read: Changes, view: &mut View) -> bool {
    if resolve_committed(&mut view.comment_state.comments, &std::mem::take(&mut read.committed)) {
        view.save_comments();
        view.layout.built = None;
    }

    // the same diffs in any order give 0 new rows; the git state (staged, ahead, a stopped rebase) still applies
    let shapes = |files: &[FileDiff]| {
        let mut sorted: Vec<_> = files.iter().map(shape).collect();

        sorted.sort_unstable();
        sorted
    };

    if shapes(&read.files) == shapes(&view.changes.files) && view.error.is_none() {
        let git = (
            &read.base,
            &read.staged,
            &read.stopped,
            read.merging,
            read.ahead,
            read.behind,
            &read.commits,
        );
        let changed = git
            != (
                &view.changes.base,
                &view.changes.staged,
                &view.changes.stopped,
                view.changes.merging,
                view.changes.ahead,
                view.changes.behind,
                &view.changes.commits,
            );

        if changed {
            // the conflicts row shows both
            let same = (read.stopped.is_some(), read.merging) == (view.changes.stopped.is_some(), view.changes.merging);

            view.layout.built = view.layout.built.filter(|_| same);

            let files = std::mem::take(&mut view.changes.files);

            view.changes = Changes { files, ..read };
            view.sync_commits();
        }

        return changed;
    }

    // the cursor stays on its row of its file
    let cur = view.cursor_spot();

    // a selection holds on files whose diff stayed
    retain_selected_files(&read, view);

    if view.layout.paints.borrow().len() > 4096 {
        view.layout.paints.borrow_mut().clear();
    }

    view.changes = read;
    view.sync_commits();
    view.error = None;
    view.layout.built = None;
    view.apply_rank(false);
    view.pending_cursor = cur;

    true
}

fn retain_selected_files(read: &Changes, view: &mut View) {
    let kept: HashSet<_> = read
        .files
        .iter()
        .map(|file| (file.path.as_str(), shape(file)))
        .collect();
    let old: HashMap<_, _> = view
        .changes
        .files
        .iter()
        .map(|file| (file.path.as_str(), shape(file)))
        .collect();

    view.selection_state.sel.retain(|path, _| {
        old.get(path.as_str())
            .is_some_and(|shape| kept.contains(&(path.as_str(), shape.clone())))
    });
}

fn sync_stash_view(view: &mut View, now: bool) -> bool {
    let at = stash::stamp(&view.id);
    if !now && at == view.stash_state.stash_at {
        return false;
    }

    view.stash_state.stash_at = at;
    view.stash_state.stash = stash::read(&view.id);

    let unnamed = |entry: &stash::Entry| !entry.asked && entry.name.is_empty();

    if view.stash_state.stash.iter().any(unnamed) {
        let ask = |entry: &mut stash::Entry| {
            entry.asked = true;
            stash::name_ask(entry)
        };

        let asks = stash::update(&view.id, |all| {
            Ok(all
                .iter_mut()
                .filter(|entry| unnamed(entry))
                .map(ask)
                .collect::<Vec<_>>())
        });

        view.operation_state.outbox.extend(asks.unwrap_or_default());
        view.stash_state.stash = stash::read(&view.id);
        view.stash_state.stash_at = stash::stamp(&view.id);
    }

    true
}

fn git_changed_view(view: &mut View) -> bool {
    let mut hit = false;

    for topic in view.topics.try_iter() {
        let Some((top, common, own)) = &view.git else { continue };

        hit |= topic_hits_repository(&topic, top, common, own);
    }

    hit
}

fn topic_hits_repository(
    topic: &crate::infra::bus::Topic,
    top: &std::path::PathBuf,
    common: &std::path::PathBuf,
    own: &std::path::PathBuf,
) -> bool {
    match &topic {
        Topic::Work(dir) => dir == top,
        Topic::Git(repo, Git::Worktree(name) | Git::Index(name)) => {
            repo == common
                && (if name.is_empty() {
                    own == common
                } else {
                    own.file_name().is_some_and(|file| file == name.as_str())
                })
        }
        Topic::Git(repo, _) => repo == common,
        Topic::Rescan(root) => top.starts_with(root) || common.starts_with(root),
        Topic::Thread(..) => false,
    }
}

fn refresh_view(view: &mut View, now: bool) {
    if view.loading.is_some() || (!now && view.loaded.is_some()) {
        return;
    }

    // PR mode: a read on a new head only (gh calls are counted)
    if !now && view.pr_src.is_some() && (view.loaded.is_some() || view.error.is_some()) {
        return;
    }

    // a commit: its diff never changes, 1 read
    if !now && view.commit_src.is_some() && (view.loaded.is_some() || view.error.is_some()) {
        return;
    }

    let (tx, rx) = crate::infra::bus::channel();

    if let Some(commit) = view.commit_src.clone() {
        let dir = view.dir.clone();

        std::thread::spawn(move || {
            let _ = tx.send(load_commit(&dir, &commit));
        });

        view.loading = Some(rx);
        return;
    }

    if let Some(src) = view.pr_src.clone() {
        std::thread::spawn(move || {
            let _ = tx.send(load_pr(&src));
        });

        view.loading = Some(rx);
        return;
    }

    let (dir, all) = (view.dir.clone(), view.all);
    let (id, open): (String, Vec<Comment>) = (
        view.id.clone(),
        view.comment_state
            .comments
            .iter()
            .filter(|comment| comment.open())
            .cloned()
            .collect(),
    );

    std::thread::spawn(move || {
        let mut result = load_from(&dir, all);

        // open comments on files with 0 uncommitted changes (in their checkouts): resolved
        if let Ok(changes) = &mut result
            && !open.is_empty()
        {
            let work = crate::engine::store::load(&id).map_or_else(|| dir.clone(), |thread| thread.work_dir());

            changes.committed = committed(&open, &work);
        }

        let _ = tx.send(result);
    });

    view.loading = Some(rx);
}

fn poll_view(view: &mut View) -> bool {
    let Some(rx) = &view.loading else {
        return false;
    };
    let Ok(result) = rx.try_recv() else { return false };

    view.loading = None;
    view.loaded = Some(Instant::now());

    // another process's push ended: the read after it has the commits' state
    if view.push_hold {
        view.push_hold = false;
        view.pushing.clear();
        view.pushing_at = None;
    }

    match result {
        Ok(read) => {
            let kept = view.row_here();
            let changed = apply_read(read, view) | auto_all(view);

            view.back_on_row(kept);
            changed
        }
        Err(error) => {
            let changed = view.error.as_deref() != Some(error.as_str());

            view.error = Some(error);
            changed
        }
    }
}
