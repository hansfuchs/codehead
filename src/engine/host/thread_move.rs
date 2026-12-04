//! `move` {repo, branch}: the owner moved the thread to another repo (the edit form). The idle
//! sessions end, thread.json points at a new worktree of REPO on BRANCH, made like a new
//! thread's (`start_worktree`); the next message resumes each agent's session there.

use super::{Host, Kind, Value, json, store};

impl Host {
    pub(crate) fn move_cmd(&mut self, request: &Value) -> Result<Value, String> {
        let text = |key: &str| request[key].as_str().unwrap_or_default().to_string();
        let (repo, branch) = (text("repo"), text("branch"));

        if repo.is_empty() || branch.is_empty() {
            return Err("move: repo and branch required".into());
        }

        if let Some(agent) = self.busy_agent() {
            return Err(format!("{agent} is mid-turn: move the thread after its turn"));
        }

        if self.setup_running {
            return Err("the worktree setup runs: move the thread after it".into());
        }

        let from = self.thread()?.work_dir().display().to_string();

        // the next message starts each session again, resumed in the new work dir
        for (_, mut live) in self.sessions.drain() {
            live.session.kill();
        }

        let thread = store::update(&self.id, |record| record.relocate(&repo, &branch))?;

        self.log(
            None,
            Kind::Moved {
                repo,
                branch: branch.clone(),
                from,
            },
        );

        if let Some(inputs) = self.inputs.clone() {
            self.start_worktree(&thread, inputs);
        }

        Ok(json!({"dir": thread.dir, "branch": branch}))
    }

    /// An agent in a turn, or waiting on its running subagents.
    fn busy_agent(&self) -> Option<String> {
        let masters = self.subagents.masters();

        self.sessions
            .iter()
            .find(|(name, live)| live.busy || masters.contains(*name))
            .map(|(name, _)| name.clone())
    }
}
