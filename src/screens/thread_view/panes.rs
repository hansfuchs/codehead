use super::{Duration, Instant, Pane, Path, PathBuf, Region, View, json, store};

impl View {
    /// Switch to view PANE. The changes view: git read at once, keys to the view.
    pub(super) fn set_pane(&mut self, pane: Pane) {
        if self.panes.pane == pane {
            return;
        }

        // the search bar shows in the chat only: another view gets the keys
        if pane != Pane::Chat {
            self.find.focus = false;
        }

        // the editor hears it lost the keys (Helix, Neovim: autosave on focus out)
        if self.panes.pane == Pane::Code {
            self.leave_code();
        }

        self.panes.pane = pane;
        self.stream.cursor = None;
        self.panes.prompt_focus = false;
        self.checkout_state.repo_focus = false;
        self.checkout_state.branch_focus = false;
        self.stream.dirty = true;

        if pane == Pane::Files {
            self.panes.files.refresh(true);
        }

        if pane == Pane::Changes {
            self.load_checkouts();
            self.panes.changes.refresh(true);
        }

        if pane == Pane::Merge {
            self.merge_sources(true);
        }
    }

    /// The merge tab's sources: the thread's checkouts, the PR links of its log. NOW: even when read under 60 s ago.
    pub(super) fn merge_sources(&mut self, now: bool) {
        if !now
            && self
                .merge_state
                .merge_sources_at
                .is_some_and(|at| at.elapsed() < Duration::from_secs(60))
        {
            return;
        }

        self.merge_state.merge_sources_at = Some(Instant::now());
        let id = self.id.clone();

        let read = move || read_merge_sources(&id);

        // tests: at once
        if cfg!(test) {
            let sources = read();

            self.apply_merge_sources(sources);
            return;
        }

        if !self.merge_state.merge_reads.waiting(&()) {
            self.merge_state.merge_reads.request((), read);
        }
    }

    pub(super) fn apply_merge_sources(
        &mut self,
        (dirs, sources): (Vec<(String, PathBuf)>, crate::screens::merge::Sources),
    ) {
        for (repo, dir) in dirs {
            self.merge_state.merge.detail.set_dir(&repo, dir);
        }

        self.merge_state.merge.detail.set_sources(sources);
    }

    /// A finished sources read: in the merge tab. True: 1 came.
    pub(super) fn poll_merge_sources(&mut self) -> bool {
        let reads = self.merge_state.merge_reads.poll();
        let any = !reads.is_empty();

        for ((), sources) in reads {
            self.apply_merge_sources(sources);
        }

        any
    }

    /// The thread's checkouts (more of them: an agent edited in another repo / worktree).
    pub(super) fn load_checkouts(&mut self) {
        if let Some(thread) = store::load(&self.id) {
            set_checkouts(self, thread);
        }

        self.checkout_state.checkout = self
            .checkout_state
            .checkout
            .min(self.checkout_state.checkouts.len().saturating_sub(1));

        // 1 checkout left: 0 repo / branch tabs to step through
        if self.checkout_state.checkouts.len() < 2 {
            self.checkout_state.repo_focus = false;
            self.checkout_state.branch_focus = false;
        }

        // the view opened on another dir (a work dir without git, the dir of the thread before): to the checkout picked
        if let Some(dir) = self
            .checkout_state
            .checkouts
            .get(self.checkout_state.checkout)
            .filter(|dir| **dir != self.panes.changes.dir())
            .cloned()
        {
            self.show_changes(&dir);
        }
    }

    /// The changes view of checkout DIR: the one shown before, else a new one.
    fn show_changes(&mut self, dir: &Path) {
        let next = self
            .panes
            .parked
            .remove(dir)
            .unwrap_or_else(|| crate::features::changes::View::new(&self.id, dir));
        let old = std::mem::replace(&mut self.panes.changes, next);

        self.panes.changes.focus_like(&old);
        self.panes.parked.insert(old.dir().to_path_buf(), old);
        self.changes_agents();
        self.panes.changes.refresh(true);
        self.stream.dirty = true;
    }

    /// The repo STEP tabs right (-1: left), wrapping: its branch picked last, else its 1st branch with work left.
    pub(super) fn step_checkout(&mut self, step: isize) {
        self.load_checkouts();
        let count = self.checkout_state.repos().len();

        self.checkout_state.checkout_tabs.i = self.checkout_state.repo();

        if self.checkout_state.checkout_tabs.step(step, count) {
            self.pick_repo(self.checkout_state.checkout_tabs.i);
        }
    }

    /// The branch STEP tabs right (-1: left) of the picked one in the picked repo, wrapping.
    pub(super) fn step_branch(&mut self, step: isize) {
        self.load_checkouts();
        let shown = self.checkout_state.shown_branches();

        self.checkout_state.branch_tabs.i = shown
            .iter()
            .position(|&i| i == self.checkout_state.checkout)
            .unwrap_or(0);

        if self.checkout_state.branch_tabs.step(step, shown.len()) {
            self.pick_branch(self.checkout_state.branch_tabs.i);
        }
    }

    /// The changes view on branch tab I of the picked repo.
    pub(super) fn pick_branch(&mut self, i: usize) {
        if let Some(&checkout) = self.checkout_state.shown_branches().get(i) {
            self.pick_checkout(checkout);
        }
    }

    /// The changes view on repo tab I.
    pub(super) fn pick_repo(&mut self, i: usize) {
        if let Some(checkout) = self.checkout_state.checkout_of_repo(i) {
            self.pick_checkout(checkout);
        }
    }

    /// The landed state of each checkout (the branch tabs' counts, the branches with work left).
    pub(super) fn read_checkout_lands(&mut self) {
        let lands = crate::domain::landed::checkouts_of(&self.id);

        self.checkout_state.checkout_lands = self
            .checkout_state
            .checkouts
            .iter()
            .map(|dir| {
                lands
                    .iter()
                    .find(|(land_dir, _)| Path::new(land_dir) == dir)
                    .map(|(_, land)| land.clone())
            })
            .collect();
    }

    /// The changes view on checkout I.
    pub(super) fn pick_checkout(&mut self, i: usize) {
        if i == self.checkout_state.checkout || i >= self.checkout_state.checkouts.len() {
            return;
        }

        self.checkout_state.checkout = i;
        self.checkout_state.checkout_picked = true;
        let dir = self.checkout_state.checkouts[i].clone();

        self.show_changes(&dir);
    }

    pub(super) fn merge_act(&mut self, act: crate::screens::merge::Act) {
        match act {
            crate::screens::merge::Act::None => {}
            crate::screens::merge::Act::Step(delta) => self.merge_state.merge.step(delta),
            crate::screens::merge::Act::Toast(toast) => self.toast(toast),
            crate::screens::merge::Act::Open(file, line) => self.open_at(&file, line),
            crate::screens::merge::Act::Prompt(text) => {
                self.stream.go_live();
                let to = self.default_to().join(", ");

                self.send_prompt(&text);
                self.toast(format!("sent to {to}"));
            }
        }
    }

    pub(super) fn changes_act(&mut self, act: crate::features::changes::Act) {
        match act {
            crate::features::changes::Act::None => {}
            crate::features::changes::Act::Toast(toast) => self.toast(toast),
            crate::features::changes::Act::Open(file, line) => self.open_at(&file, line),
            crate::features::changes::Act::ToggleSplit => self.toggle_split(),
            crate::features::changes::Act::Commit(scope) => self.ship(scope),
            // the ship section's agent steps: a message to the thread's agents (0 sub-thread)
            crate::features::changes::Act::Task(task) => {
                self.stream.go_live();
                let to = self.default_to().join(", ");

                self.send_prompt(&task);
                self.toast(format!("ship step sent to {to}"));
            }
            crate::features::changes::Act::Send(text) => {
                self.stream.go_live();
                let to = self.default_to().join(", ");

                self.send_prompt(&text);
                self.toast(format!("review comments sent to {to}"));
            }
            // an @agent in a comment / reply: to that agent now, the comment's thread along
            crate::features::changes::Act::Mention { to, text, context } => {
                self.stream.go_live();
                self.bring_front(&to);
                self.prompt.pending.push(super::pending::Pending::new(&text));
                self.stream.dirty = true;
                self.host(
                    "send",
                    json!({"op": "prompt", "text": text, "to": to, "context": context}),
                );
                self.toast(format!("comment sent to {}", to.join(", ")));
            }
            crate::features::changes::Act::Yazi(path) => self.panes.yazi = Some(path),
            crate::features::changes::Act::Checkout(root) => {
                self.load_checkouts();

                match self
                    .checkout_state
                    .checkouts
                    .iter()
                    .position(|dir| crate::features::changes::same_dir(dir, &root))
                {
                    Some(i) => self.pick_checkout(i),
                    None => self.toast(format!("{}: 0 checkout of this thread", root.display())),
                }
            }
        }
    }

    pub(super) fn files_act(&mut self, act: crate::features::files::Act) {
        match act {
            crate::features::files::Act::None => {}
            crate::features::files::Act::Toast(toast) => self.toast(toast),
            crate::features::files::Act::Open(path) => {
                let file = path.strip_prefix(&self.cwd).map_or_else(
                    |_| path.display().to_string(),
                    |relative| relative.display().to_string(),
                );

                self.open_at(&file, 1);
            }
            crate::features::files::Act::Browse(url) => self.browse(&url),
            crate::features::files::Act::Yazi(path) => self.panes.yazi = Some(path),
            crate::features::files::Act::Prompt(path) => self.yazi_picked(&[path.display().to_string()]),
        }
    }

    fn browse(&mut self, url: &str) {
        if !super::outside::open_url(url) {
            self.toast(format!("not a web link: {url}"));
        }
    }

    /// yazi's pick (the chooser file): its paths into the prompt.
    pub(super) fn yazi_picked(&mut self, paths: &[String]) {
        if paths.is_empty() {
            return;
        }

        let shown: Vec<String> = paths
            .iter()
            .map(|path| {
                Path::new(path)
                    .strip_prefix(&self.cwd)
                    .map_or_else(|_| path.clone(), |relative| relative.display().to_string())
            })
            .collect();

        if self.chat_idle() {
            self.set_region(Region::Prompt);
        }

        self.prompt_edit().insert(&format!("{} ", shown.join(" ")));
        self.toast(format!("in the prompt: {}", shown.join(" ")));
    }

    /// The IDE (setting `editor`) at <FILE:LINE> of the worktree (VS Code: the window that has it open).
    pub(super) fn open_at(&mut self, file: &str, line: u32) {
        let cwd = self.cwd.clone();

        self.open_editor(
            |key| crate::infra::editor::args_at(key, &cwd, file, line),
            Some((file, line)),
            &format!("{file}:{line}"),
        );
    }

    /// portless: read this thread's live URLs every 5 s (on a thread). 0 portless, 0 worktree: 0.
    pub(super) fn poll_urls(&mut self) {
        if let Some(rx) = &self.urls_state.urls_read
            && let Ok(urls) = rx.try_recv()
        {
            self.urls_state.urls_read = None;
            self.urls_state.urls = urls;
        }

        if cfg!(test)
            || self.urls_state.urls_read.is_some()
            || self
                .urls_state
                .urls_at
                .is_some_and(|at| at.elapsed() < Duration::from_secs(5))
        {
            return;
        }

        self.urls_state.urls_at = Some(Instant::now());

        let Some(prefix) = store::load(&self.id)
            .filter(|thread| thread.worktree.is_some())
            .and_then(|thread| thread.branch)
            .map(|branch| crate::infra::portless::prefix(&branch))
        else {
            return;
        };

        if !crate::infra::portless::active() {
            return;
        }

        let (tx, rx) = crate::infra::bus::channel();

        std::thread::spawn(move || {
            let _ = tx.send(crate::infra::portless::urls_of(
                &crate::infra::portless::routes(),
                &prefix,
            ));
        });

        self.urls_state.urls_read = Some(rx);
    }
}

fn read_merge_sources(id: &str) -> (Vec<(String, PathBuf)>, crate::screens::merge::Sources) {
    let Some(thread) = store::load(id) else {
        return (Vec::new(), crate::screens::merge::Sources::default());
    };

    let checkouts: Vec<(PathBuf, Option<String>)> = thread
        .all_checkouts()
        .into_iter()
        .map(|checkout| (PathBuf::from(checkout.dir), checkout.branch))
        .collect();
    let dirs = checkouts
        .iter()
        .filter_map(|(dir, _)| crate::infra::gh::repo_of_dir(dir).map(|repo| (repo, dir.clone())))
        .collect();
    let log = std::fs::read_to_string(store::events_path(id)).unwrap_or_default();

    (
        dirs,
        crate::screens::merge::Sources {
            checkouts,
            links: crate::infra::gh::pr_urls(&log),
        },
    )
}

fn set_checkouts(view: &mut View, thread: store::Thread) {
    let thread = crate::engine::checkouts::prune(&thread).unwrap_or(thread);
    let mut all: Vec<store::Checkout> = thread
        .all_checkouts()
        .into_iter()
        .filter(|checkout| Path::new(&checkout.dir).is_dir())
        .collect();

    // a work dir without git (codehead started outside of a repo), agents in a repo: the changes of the repos only
    if all
        .iter()
        .any(|checkout| crate::domain::threads::repo_root(Path::new(&checkout.dir)).is_some())
    {
        all.retain(|checkout| crate::domain::threads::repo_root(Path::new(&checkout.dir)).is_some());
    }

    let name = |checkout: &store::Checkout| {
        let dir = Path::new(&checkout.dir);
        let root = crate::domain::threads::repo_root(dir).unwrap_or_else(|| dir.to_path_buf());

        root.file_name().map_or_else(
            || checkout.dir.clone(),
            |file_name| file_name.to_string_lossy().into_owned(),
        )
    };

    view.checkout_state.checkout_repos = all.iter().map(name).collect();

    view.checkout_state.checkout_branches = all
        .iter()
        .map(|checkout| {
            checkout
                .branch
                .clone()
                .unwrap_or_else(|| crate::domain::threads::current_branch(Path::new(&checkout.dir)))
        })
        .map(|branch| if branch.is_empty() { "detached".into() } else { branch })
        .collect();

    // the newest `git worktree add` is the thread's work, unless the owner picked or the thread has its own worktree
    let work = thread.work_dir();
    let canon = |path: &Path| std::fs::canonicalize(path).ok();
    let real = |path: &Path| crate::domain::threads::repo_root(path).and_then(|root| canon(&root));
    let main = |path: &Path| real(path).is_some_and(|root| Some(root) == canon(path));
    let repo = real(&work);

    // (a submodule's root follows to the superproject too: linked worktrees only)
    let moved = main(&work)
        .then(|| {
            all.iter().rposition(|checkout| {
                crate::domain::threads::linked_worktree(Path::new(&checkout.dir))
                    && real(Path::new(&checkout.dir)) == repo
            })
        })
        .flatten();

    view.checkout_state.checkouts = all.into_iter().map(|checkout| PathBuf::from(checkout.dir)).collect();

    pick_shown(view, moved);
}

/// The checkout the changes show: the owner's pick, else the one they type in, else the one the work MOVED to.
fn pick_shown(view: &mut View, moved: Option<usize>) {
    // the owner's pick is a dir: its index moves when an earlier checkout goes
    let picked = view
        .checkout_state
        .checkouts
        .iter()
        .position(|dir| view.checkout_state.checkout_picked && dir == view.panes.changes.dir());

    view.checkout_state.checkout_picked = picked.is_some();

    if let Some(at) = picked {
        view.checkout_state.checkout = at;
    } else {
        // the owner types in the changes view: it moves once they are done
        let typed = view
            .checkout_state
            .checkouts
            .iter()
            .position(|dir| view.panes.changes.typing() && dir == view.panes.changes.dir());

        view.checkout_state.checkout = typed.or(moved).unwrap_or(0);
    }
}
