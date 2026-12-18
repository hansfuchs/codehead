//! The keys of the section `start`, what each way out of a line does, and the start itself.

use super::start_checks::{CheckKey, Checked};
use super::start_lines::{Mark, StartLine, Step, Way};
use super::{Act, App, Field, Job, KeyCode, KeyEvent, Position, Reads, Rect, Suspend, Target, Where};
use crate::engine::accounts;
use crate::infra::git_stash;
use std::path::PathBuf;

pub(super) struct StartSection {
    /// The line under the cursor, the way under it.
    pub(super) step: Step,
    pub(super) way: usize,
    /// The owner's word on the sandbox. Never kept in a draft.
    pub(super) allowed: Option<Allowed>,
    pub(super) failed: Option<Failed>,
    pub(super) checks: Reads<CheckKey, Checked>,
    pub(super) checked: Option<(CheckKey, Checked)>,
    /// The agents the form picked by itself, and whether they are the repo's last start's.
    pub(super) auto_picks: Vec<String>,
    pub(super) from_last: bool,
    /// The agents of the last start that are gone or work in another space.
    pub(super) gone: Vec<String>,
    /// The drawn lines and their ways.
    pub(super) areas: Vec<(Rect, Step, Option<usize>)>,
}

/// The agents the owner lets out of the sandbox on this thread, in this repo and space only.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Allowed {
    agents: Vec<String>,
    repo: Option<PathBuf>,
    space: Option<String>,
}

/// A start that failed: the form says why while TARGET is still the target.
pub(super) struct Failed {
    pub(super) target: Target,
    pub(super) reason: String,
    /// The files with local changes in the way of the branch switch.
    pub(super) files: Vec<String>,
}

impl Failed {
    /// A file in its way still has local changes (0 files: 0 cause to see).
    pub(super) fn holds(&self, dirty: &[String]) -> bool {
        self.files.is_empty() || self.files.iter().any(|file| dirty.contains(file))
    }
}

impl Default for StartSection {
    fn default() -> Self {
        StartSection {
            step: Step::Space,
            way: 0,
            allowed: None,
            failed: None,
            checks: Reads::default(),
            checked: None,
            auto_picks: Vec::new(),
            from_last: false,
            gone: Vec::new(),
            areas: Vec::new(),
        }
    }
}

impl StartSection {
    /// The index of the line under the cursor; its line is gone: the next open one, else the 1st.
    pub(super) fn at(&self, lines: &[StartLine]) -> usize {
        lines
            .iter()
            .position(|line| line.step == self.step)
            .or_else(|| lines.iter().position(StartLine::blocks))
            .unwrap_or(0)
    }

    pub(super) fn focus(&mut self, step: Step) {
        self.step = step;
        self.way = 0;
    }
}

impl App {
    /// `ctrl+enter`: to the next open line, else the thread starts.
    pub(super) fn start(&mut self) {
        self.sync_task_space();

        if self.task_title().is_empty() {
            self.compose.field = Field::Prompt;
            self.toast("type the task first", true);
            return;
        }

        if let Some(line) = self.next_open_line() {
            return self.go_to_open_line(&line);
        }

        let target = match self.target() {
            Ok(target) => target,
            Err(error) => return self.toast(error, true),
        };

        match self.space_adopt() {
            Ok(()) => self.start_agents(target),
            Err(error) => self.start_failed(target, &error),
        }
    }

    fn go_to_open_line(&mut self, line: &StartLine) {
        if !line.files.is_empty() {
            // the owner may have just dealt with the files: git is read again now, not in 5 s
            self.compose.start.checks.invalidate();
        }

        match line.ways.as_slice() {
            [Way::GoTo(field)] if !self.space_pills(line) => self.go_to(*field),
            _ => self.focus_start_line(line.step),
        }
    }

    /// The open line after the one under the cursor, around the end.
    fn next_open_line(&self) -> Option<StartLine> {
        let lines = self.start_lines();

        let after = if self.compose.field == Field::Start {
            self.compose.start.at(&lines) + 1
        } else {
            0
        };

        let (before, rest) = lines.split_at(after.min(lines.len()));

        rest.iter().chain(before).find(|line| line.blocks()).cloned()
    }

    pub(super) fn focus_start_line(&mut self, step: Step) {
        self.compose.field = Field::Start;
        self.compose.start.focus(step);
    }

    /// The short form picks the space on its line; the full form has the row `space`.
    pub(super) fn space_pills(&self, line: &StartLine) -> bool {
        self.compose.simple && line.step == Step::Space
    }

    pub(super) fn on_space_pills(&self) -> bool {
        let lines = self.start_lines();

        lines
            .get(self.compose.start.at(&lines))
            .is_some_and(|line| self.space_pills(line))
    }

    /// The keys to FIELD; the short form lacks it: the full form.
    fn go_to(&mut self, field: Field) {
        if !self.fields().contains(&field) {
            self.more_options();
        }

        self.compose.field = field;
    }

    /// The start of TARGET failed with ERROR: the form is back as it was, the line says why.
    pub(crate) fn start_failed(&mut self, target: Target, error: &str) {
        let switch = matches!(target, Target::Checkout { stash: false, .. });

        // git lists the files in the way with a tab in front
        let files: Vec<String> = error
            .lines()
            .filter_map(|line| line.strip_prefix('\t'))
            .filter(|_| switch)
            .map(|file| file.trim().to_string())
            .collect();
        let mut reason: Vec<&str> = error.lines().take(1).collect();

        reason.extend(error.lines().skip(1).filter(|line| line.contains("git stash \"")));
        let reason = reason.join(" · ");
        let reason = reason.trim_start_matches("error: ").trim_start_matches("fatal: ");

        let step = if files.is_empty() { Step::Failed } else { Step::Branch };

        self.compose.start.checks.invalidate();
        self.compose.start.checked = None;
        self.compose.start.failed = Some(Failed {
            target,
            reason: reason.to_string(),
            files,
        });
        self.focus_start_line(step);
    }

    pub(super) fn start_key(&mut self, key: KeyEvent) {
        let lines = self.start_lines();
        let at = self.compose.start.at(&lines);
        let last = lines.len().saturating_sub(1);

        // the last line went while the keys were here
        let Some(line) = lines.get(at) else {
            return self.leave_start(key.code);
        };

        let step = line.step;
        let way = self.compose.start.way.min(line.ways.len().saturating_sub(1));

        self.compose.start.step = step;
        self.compose.start.way = way;

        match key.code {
            KeyCode::Up if at == 0 => self.go_field(-1),
            KeyCode::Up => self.compose.start.focus(lines[at - 1].step),
            KeyCode::Down if at == last => self.go_field(1),
            KeyCode::Down => self.compose.start.focus(lines[at + 1].step),
            _ if self.space_pills(line) => {
                self.space_pick_key(key);
            }
            KeyCode::Left => self.compose.start.way = way.saturating_sub(1),
            KeyCode::Right => self.compose.start.way = (way + 1).min(line.ways.len().saturating_sub(1)),
            KeyCode::Enter => self.take_way(line.ways.get(way).cloned()),
            _ => {}
        }
    }

    fn leave_start(&mut self, code: KeyCode) {
        match code {
            KeyCode::Up => self.go_field(-1),
            KeyCode::Down => self.go_field(1),
            _ => {}
        }
    }

    /// A click on a line: the cursor there; on one of its ways: that way.
    pub(super) fn start_click(&mut self, at: Position) -> bool {
        let Some((_, step, way)) = self
            .compose
            .start
            .areas
            .iter()
            .rev()
            .find(|(area, _, _)| area.contains(at))
            .copied()
        else {
            return false;
        };

        self.focus_start_line(step);

        let Some(way) = way else { return true };

        if step == Step::Space && self.compose.simple {
            self.click_space(way);
            return true;
        }

        let line = self.start_lines().into_iter().find(|line| line.step == step);

        self.take_way(line.and_then(|line| line.ways.get(way).cloned()));

        true
    }

    fn take_way(&mut self, way: Option<Way>) {
        let Some(way) = way else { return };

        match way {
            Way::GoTo(field) => self.go_to(field),
            Way::NewAgent => self.run(Act::NewAgent),
            Way::Lead(_) => self.drop_picks_out_of_reach(),
            Way::Allow => {
                self.compose.start.allowed = Some(Allowed {
                    agents: self.unsandboxed_agents(),
                    repo: self.cfg.repo.clone(),
                    space: self.thread_space(),
                });
            }
            Way::Join(key) => {
                self.join_space(&key);
            }
            Way::SignIn(provider) => self.sign_in_space(provider),
            Way::StashSwitch => self.repository.stash = true,
            Way::OwnWorktree => self.take_own_worktree(),
            Way::CurrentBranch => self.take_where(&Where::Current),
            Way::PutBack(commit) => self.put_back(commit),
        }
    }

    /// The owner let AGENT out of the sandbox in this repo and space.
    pub(super) fn allowed(&self, agent: &String) -> bool {
        self.compose.start.allowed.as_ref().is_some_and(|allowed| {
            allowed.repo == self.cfg.repo && allowed.space == self.thread_space() && allowed.agents.contains(agent)
        })
    }

    /// Subscription KEY joins the thread's space.
    fn join_space(&mut self, key: &str) -> bool {
        let Some(space) = self.thread_space() else {
            return false;
        };

        if let Err(error) = crate::domain::spaces::file::add_subscription(&self.task_space.dir, &space, key) {
            self.toast(error, true);
            return false;
        }

        if let Some(known) = self.task_space.spaces.iter_mut().find(|known| known.id == space) {
            known.subscriptions.push(key.to_string());
        }

        true
    }

    fn sign_in_space(&mut self, provider: &str) {
        let Some(space) = self.thread_space() else { return };

        if self.join_space(&accounts::key(provider, Some(&space))) {
            self.suspend = Some(Suspend::SignIn {
                provider: provider.to_string(),
                name: space,
            });
        }
    }

    /// The branch in the way gets a worktree; a shared checkout: a new branch + worktree.
    fn take_own_worktree(&mut self) {
        match self.target() {
            Ok(Target::Checkout {
                branch, switch: true, ..
            }) if !self.repository.checkouts.contains_key(&branch) => {
                self.compose.target = Some(Target::Branch(branch));
            }
            _ => self.take_where(&Where::NewWorktree),
        }
    }

    fn take_where(&mut self, choice: &Where) {
        if let Some(i) = self.repository.wheres.iter().position(|listed| listed == choice) {
            self.pick_where(i);
        }
    }

    fn put_back(&mut self, commit: String) {
        let Some(repo) = self.cfg.repo.clone() else { return };

        self.job(move || Job::PutBack(git_stash::pop(&repo, &commit)));
    }

    /// The stashed files are back, or still in the stash: ERROR says why.
    pub(super) fn files_put_back(&mut self, result: Result<Vec<String>, String>) {
        self.compose.start.checks.invalidate();

        match result {
            Ok(files) => {
                self.compose.start.checked = None;
                self.toast(
                    format!("{} back", crate::domain::naming::counted(files.len(), "file")),
                    false,
                );
            }
            Err(error) => self.toast(format!("the stash stays: {error}"), true),
        }
    }

    /// The right end of the section's label: what is left to do.
    pub(super) fn start_state(&self, lines: &[StartLine]) -> String {
        if self.task_title().is_empty() {
            return "type the task first".into();
        }

        let open = lines.iter().filter(|line| line.blocks()).count();
        let notes = lines
            .iter()
            .filter(|line| !line.blocks() && line.mark != Mark::Done)
            .count();

        let mut state = if open == 0 {
            "ready".to_string()
        } else {
            format!("{open} open")
        };

        if notes > 0 {
            state.push_str(" · ");
            state.push_str(&crate::domain::naming::counted(notes, "note"));
        }

        state
    }
}
