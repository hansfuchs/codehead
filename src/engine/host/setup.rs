use super::{Host, Input, Kind, Path, PathBuf, Sender, json, pin_branch, store};

impl Host {
    /// Thread T's setup is pending: it runs on a thread (a `setup` tool run in the log); the
    /// messages wait until it ends.
    pub(crate) fn start_setup(&mut self, thread: &store::Thread, tx: Sender<Input>) {
        let Some(work_tree) = thread.worktree.as_deref() else {
            return;
        };

        let scripts = ["setup", "resume"].map(|kind| crate::infra::worktree_setup::script(Path::new(work_tree), kind));
        let container = crate::engine::remote::tier_of(Some(thread)) == crate::infra::sandbox::Tier::Container;

        let Some((_, label, _)) = scripts.into_iter().flatten().next().or_else(|| {
            // the container tier: its image is ready before the 1st turn, script or not
            container.then(|| (Vec::new(), "container image".to_string(), false))
        }) else {
            let _ = store::update(&self.id, |stored| stored.setup = None);

            return;
        };

        self.setup_running = true;
        self.log(
            Some("setup"),
            Kind::Tool {
                id: "setup".into(),
                name: "Bash".into(),
                input: json!({"command": label, "description": "worktree setup: the 1st turn waits for it"}),
            },
        );
        let thread = thread.clone();

        std::thread::spawn(move || {
            let (label, ok, out) = crate::engine::setup_snapshot::run_setup(&thread)
                .unwrap_or_else(|| ("setup".into(), true, String::new()));
            let _ = tx.send(Input::Setup(label, ok, out));
        });
    }
    /// The setup ended: its result in the log, the waiting messages go out (a failed setup: with
    /// a note on it).
    pub(crate) fn setup_done(&mut self, label: &str, ok: bool, out: String) {
        self.setup_running = false;
        self.log(
            Some("setup"),
            Kind::ToolResult {
                id: "setup".into(),
                ok,
                output: out,
            },
        );
        let status = if ok { "done" } else { "failed" };
        let _ = store::update(&self.id, |thread| thread.setup = Some(status.into()));
        let note = (!ok).then(|| format!("[codehead: the worktree setup (`{label}`) failed; its output is in the thread. Make the environment work first.]"));

        self.release_queue(note.as_deref());
    }
    /// A new thread (`kickoff`): its task to its agents, as the owner's `prompt` (the UI started
    /// the host and opened the view at once, 0 wait for a reply).
    pub(crate) fn kickoff(&mut self, thread: &store::Thread) {
        if !thread.kickoff {
            return;
        }

        // off first: a host that dies after this line never sends the task twice
        let _ = store::update(&self.id, |stored| stored.kickoff = false);

        if let Err(error) = self.cmd(&json!({"op": "prompt", "to": thread.agents, "text": thread.task})) {
            self.log(
                None,
                Kind::Error {
                    message: format!("task not sent: {error}"),
                },
            );
        }

        self.deliver_later();
    }
    /// A new thread's worktree (`worktree_pending`): `git fetch` + `git worktree add`, the local
    /// files, a port, off the host loop; messages wait for its end.
    pub(crate) fn start_worktree(&mut self, thread: &store::Thread, tx: Sender<Input>) {
        let Some(branch) = thread.worktree_pending.clone() else {
            return;
        };

        self.setup_running = true;
        self.log(Some("setup"), Kind::Tool { id: "worktree".into(), name: "Bash".into(), input: json!({"command": format!("git worktree add {branch}"), "description": "the thread's worktree: the 1st turn waits for it"}) });
        let repo = PathBuf::from(&thread.dir);
        let stashes = thread.stashes.clone();

        std::thread::spawn(move || {
            let result = prepare_worktree(&repo, &branch, &stashes);

            let _ = tx.send(Input::Worktree(result));
        });
    }
    /// The worktree is there (or failed): in thread.json, then its setup script, else the waiting
    /// messages go out (a failed worktree: with a note, the agents are in the main checkout).
    pub(crate) fn worktree_done(&mut self, created: Result<MadeWorktree, String>, tx: Sender<Input>) {
        let branch = self
            .thread()
            .ok()
            .and_then(|thread| thread.worktree_pending)
            .unwrap_or_default();

        match created {
            Ok(made) => {
                finish_worktree_setup(tx, &branch, &made, self);
            }
            Err(error) => self.worktree_failed(&branch, &error),
        }
    }

    /// 0 worktree: the agents work in the main checkout. The stashed files stay in git (the owner
    /// may have changes there) and in the record; the output says how to apply them.
    fn worktree_failed(&mut self, branch: &str, error: &str) {
        let thread = self.thread().unwrap_or_default();
        let mut output = vec![error.to_string()];

        output.extend(crate::domain::threads::restore_stashes(&thread.stashes, None).stay_lines);
        self.log(
            Some("setup"),
            Kind::ToolResult {
                id: "worktree".into(),
                ok: false,
                output: output.join("\n"),
            },
        );

        let _ = store::update(&self.id, |stored| {
            stored.worktree_pending = None;
        });

        self.setup_running = false;
        let dir = thread.dir;
        let note = format!(
            "[codehead: the worktree for branch `{branch}` failed ({error}): you are in the main checkout {dir}. Ask the owner before you edit files.]"
        );

        self.release_queue(Some(&note));
    }

    /// The agents of the waiting messages: their sessions start now (a harness boots for seconds),
    /// the messages still wait. 0 boot while the worktree is not there (the session's dir).
    pub(crate) fn boot_queued(&mut self) {
        if self.thread().is_ok_and(|thread| thread.worktree_pending.is_some()) {
            return;
        }

        let mut agents: Vec<String> = self.queue.iter().map(|(agent, _)| agent.clone()).collect();

        agents.sort();
        agents.dedup();

        for agent in agents {
            // an error shows at the delivery (the message's own error event)
            let _ = self.ensure(&agent);
        }
    }
    /// A thread on main: `git pull --ff-only` off the host loop; messages wait for its end.
    pub(crate) fn start_pull(&mut self, thread: &store::Thread, tx: Sender<Input>) {
        self.setup_running = true;
        self.log(Some("setup"), Kind::Tool { id: "pull".into(), name: "Bash".into(), input: json!({"command": "git pull --ff-only", "description": "main up to date: the 1st turn waits for it"}) });
        let dir = thread.work_dir();

        std::thread::spawn(move || {
            let (ok, out) = match crate::domain::threads::update_default(&dir) {
                None => (true, "0 pull: not on main / master with an upstream".to_string()),
                Some(Ok(branch)) => (true, format!("{branch} up to date")),
                Some(Err(error)) => (false, error),
            };

            let _ = tx.send(Input::Pull(ok, out));
        });
    }
    /// The pull ended: its result in the log, the waiting messages go out (a failed pull: with a
    /// note on it, the agents work on the local main).
    pub(crate) fn pull_done(&mut self, ok: bool, out: String) {
        self.setup_running = false;
        self.log(
            Some("setup"),
            Kind::ToolResult {
                id: "pull".into(),
                ok,
                output: out,
            },
        );
        let _ = store::update(&self.id, |thread| thread.pull = false);
        let note = (!ok).then_some(
            "[codehead: `git pull --ff-only` of main failed (output in the thread): main may be behind its upstream.]",
        );

        self.release_queue(note);
    }
}

fn set_pending_setup(setup: bool, thread: &mut store::Thread) {
    if setup {
        thread.setup = Some("pending".into());
    }
}

fn finish_worktree_setup(tx: Sender<Input>, branch: &String, made: &MadeWorktree, host: &mut Host) {
    let worktree = made.path.as_path();
    let mut output = vec![format!("{} on {branch}", worktree.display())];

    output.extend(made.restored.back.iter().cloned());
    host.log(
        Some("setup"),
        Kind::ToolResult {
            id: "worktree".into(),
            ok: true,
            output: output.join("\n"),
        },
    );

    if !made.restored.stay.is_empty() {
        // an error shows in the chat, a tool's output only once the owner opens it
        host.log(
            None,
            Kind::Error {
                message: made.restored.stay_lines.join("\n"),
            },
        );
    }

    // the container tier: its image is made (or built) before the 1st turn, script or not
    let setup = crate::infra::worktree_setup::script(worktree, "setup").is_some()
        || crate::engine::remote::tier_of(host.thread().ok().as_ref()) == crate::infra::sandbox::Tier::Container;
    let path = worktree.display().to_string();

    let base_commit = crate::infra::git::line(worktree, &["rev-parse", "HEAD"]);

    let updated = store::update(&host.id, |thread| {
        thread.base_commit = base_commit;
        thread.worktree = Some(path);
        thread.branch = Some(branch.clone());
        thread.port = Some(made.port);
        thread.worktree_pending = None;
        thread.stashes.clone_from(&made.restored.stay);

        set_pending_setup(setup, thread);
    });

    match updated {
        Ok(thread) if setup => {
            host.setup_running = false;
            host.start_setup(&thread, tx);

            if host.setup_running {
                // the sessions boot during the setup (the worktree is there)
                host.boot_queued();
            } else {
                host.release_queue(None);
            }
        }
        _ => {
            host.setup_running = false;
            host.release_queue(None);
        }
    }
}

/// A worktree the host made for its thread.
pub(crate) struct MadeWorktree {
    path: PathBuf,
    port: u16,
    /// What an unarchive put back, and what stays in git.
    restored: crate::domain::threads::Restored,
}

fn prepare_worktree(repo: &Path, branch: &str, stashes: &[store::Stash]) -> Result<MadeWorktree, String> {
    let path = crate::domain::threads::add_worktree(repo, branch)?;

    // the worktree stays on the branch
    pin_branch(&path, branch);

    // before the local files (.env …): a stash goes back only into a clean checkout
    let restored = crate::domain::threads::restore_stashes(stashes, Some(&path));

    crate::infra::worktree_setup::copy_includes(repo, &path);

    Ok(MadeWorktree {
        path,
        port: crate::infra::worktree_setup::free_port(&store::all()),
        restored,
    })
}
