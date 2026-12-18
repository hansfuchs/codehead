//! The lines of the form's section `start`: what stops this start, what to know before it, where
//! it runs. `ctrl+enter` starts once 0 line is open.

use super::{App, Field, Target, Where, start_checks::Checked, tilde};
use crate::domain::naming::counted;
use crate::domain::{devices, spaces};
use crate::engine::accounts;
use crate::infra::sandbox::Tier;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Step {
    Space,
    Agents,
    Sandbox,
    /// 0 subscription of this provider in the thread's space.
    Login(&'static str),
    Branch,
    /// The last start failed, and 0 other line says why.
    Failed,
    Shared,
    Stash,
    Where,
    RunsOn,
}

impl Step {
    pub(super) fn label(self) -> &'static str {
        match self {
            Step::Space => "space",
            Step::Agents => "agents",
            Step::Sandbox => "sandbox",
            Step::Login(_) => "login",
            Step::Branch => "branch",
            Step::Failed => "failed",
            Step::Shared => "shared",
            Step::Stash => "stash",
            Step::Where => "where",
            Step::RunsOn => "runs on",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Mark {
    /// The start waits for the owner here.
    Open,
    Done,
    Note,
    /// The last start failed here, or git refuses it.
    Failed,
}

/// What `enter` does on a line.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Way {
    GoTo(Field),
    NewAgent,
    /// This agent leads: the picks out of the space's reach go.
    Lead(String),
    Allow,
    Join(String),
    SignIn(&'static str),
    StashSwitch,
    OwnWorktree,
    CurrentBranch,
    /// The stash of this commit.
    PutBack(String),
}

impl Way {
    pub(super) fn label(&self) -> String {
        match self {
            Way::GoTo(Field::Agents) => "pick".into(),
            Way::GoTo(Field::Title) => "another title".into(),
            Way::GoTo(Field::Where) => "another branch".into(),
            Way::GoTo(Field::Repo) => "another repo".into(),
            Way::GoTo(Field::Access) => "change its access".into(),
            Way::GoTo(_) => "go there".into(),
            Way::NewAgent => "make the 1st one".into(),
            Way::Lead(name) => format!("{name} leads"),
            Way::Allow => "allow here".into(),
            Way::Join(key) => accounts::label(key),
            Way::SignIn(provider) => format!("+ sign in {provider}"),
            Way::StashSwitch => "stash + switch".into(),
            Way::OwnWorktree => "own worktree".into(),
            Way::CurrentBranch => "current branch".into(),
            Way::PutBack(_) => "put them back".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct StartLine {
    pub(super) step: Step,
    pub(super) mark: Mark,
    pub(super) text: String,
    /// The files the line is about.
    pub(super) files: Vec<String>,
    pub(super) ways: Vec<Way>,
}

impl StartLine {
    fn new(step: Step, mark: Mark, text: String, ways: Vec<Way>) -> StartLine {
        StartLine {
            step,
            mark,
            text,
            files: Vec::new(),
            ways,
        }
    }

    /// The start does not run while this line is as it is. A failed start with 0 files in the way
    /// may run again.
    pub(super) fn blocks(&self) -> bool {
        self.mark == Mark::Open || (self.mark == Mark::Failed && !self.files.is_empty())
    }
}

impl App {
    /// The short form: every line. The full form shows the done ones in its fields, but for the
    /// owner's word on the sandbox.
    pub(super) fn start_lines(&self) -> Vec<StartLine> {
        let mut lines: Vec<StartLine> = self.space_line().into_iter().collect();

        lines.push(self.agents_line());
        lines.extend(self.sandbox_line());
        lines.extend(self.login_lines());

        // 0 title yet: 0 branch to speak of
        let target = self.target();

        if !self.task_title().is_empty() {
            lines.extend(self.branch_line(&target));
        }

        if let Ok(target) = &target {
            lines.extend(self.failed_line(target));
            lines.extend(self.shared_line(target));
        }

        lines.extend(self.stash_line());
        lines.push(self.where_line(&target));
        lines.push(self.runs_on_line());

        if !self.compose.simple {
            lines.retain(|line| line.mark != Mark::Done || line.step == Step::Sandbox);
        }

        lines
    }

    fn space_line(&self) -> Option<StartLine> {
        if !self.space_row_shown() {
            return None;
        }

        let repo = self.repository.repo.as_ref().map_or("", |repo| repo.name.as_str());

        let (mark, text) = match &self.task_space.picked {
            Some(id) => (Mark::Done, format!("adds {repo} to {}", self.task_space.name_of(id))),
            None => (Mark::Open, format!("{repo} is in 0 space")),
        };

        Some(StartLine::new(Step::Space, mark, text, vec![Way::GoTo(Field::Space)]))
    }

    fn agents_line(&self) -> StartLine {
        if self.agent_list.agents.is_empty() {
            return StartLine::new(Step::Agents, Mark::Open, "0 agents yet".into(), vec![Way::NewAgent]);
        }

        let agents: Vec<&str> = self.task_agents().iter().map(|agent| agent.name.as_str()).collect();
        let left_out = self.left_out();
        let pick = vec![Way::GoTo(Field::Agents)];

        let Some(text) = super::task_agents::who_leads(&agents) else {
            let text = left_out.unwrap_or_else(|| "0 picked".into());

            return StartLine::new(Step::Agents, Mark::Open, format!("{text} · the 1st pick leads"), pick);
        };

        // the 1st pick is out of the space's reach: 0 other agent leads in its place unasked
        if let (Some(pick), Some(next)) = (self.compose.picks.first(), agents.first())
            && pick != next
        {
            let out = left_out.unwrap_or_else(|| format!("{pick} is not here"));
            let ways = vec![Way::Lead((*next).to_string()), Way::GoTo(Field::Agents)];

            return StartLine::new(Step::Agents, Mark::Open, format!("{out} · the 1st pick leads"), ways);
        }

        match left_out {
            Some(out) => StartLine::new(Step::Agents, Mark::Note, format!("{text} · {out}"), pick),
            None => StartLine::new(Step::Agents, Mark::Done, text, pick),
        }
    }

    /// The agents of the last start here that are gone, the picked ones of another space.
    fn left_out(&self) -> Option<String> {
        let here = self.thread_space();
        let mut said: Vec<String> = Vec::new();

        let picked = self.compose.start.gone.iter().chain(&self.compose.picks);
        let (known, gone): (Vec<&String>, Vec<&String>) = picked.partition(|name| self.agent_named(name).is_some());

        if !gone.is_empty() {
            let names: Vec<&str> = gone.iter().map(|name| name.as_str()).collect();

            said.push(format!("gone since the last start here: {}", names.join(", ")));
        }

        said.extend(
            known
                .into_iter()
                .filter_map(|name| self.agent_named(name))
                .filter_map(|agent| Some((&agent.name, agent.space.as_deref()?)))
                .filter(|(_, only)| !spaces::meet(Some(only), here.as_deref()))
                .map(|(name, only)| format!("{name} works in {} only", self.task_space.name_of(only))),
        );

        (!said.is_empty()).then(|| said.join(" · "))
    }

    /// The picked agents with 0 sandbox in a thread of a space while other spaces exist: the host
    /// refuses them without the owner's word (`walls::refusal`).
    pub(super) fn unsandboxed_agents(&self) -> Vec<String> {
        let walled = self.thread_space().is_some() || self.space_row_shown();
        if !walled || self.task_space.spaces.len() < 2 {
            return Vec::new();
        }

        let off = self.task_tier() == Tier::Off;

        self.task_agents()
            .iter()
            .filter(|agent| off || agent.unsandboxed)
            .map(|agent| agent.name.clone())
            .collect()
    }

    /// The device of the task: the owner's pick, else the settings'.
    fn task_tier(&self) -> Tier {
        self.compose
            .sidebar
            .device
            .as_deref()
            .and_then(Tier::parse)
            .unwrap_or_else(crate::infra::sandbox::tier)
    }

    fn sandbox_line(&self) -> Option<StartLine> {
        let agents = self.unsandboxed_agents();
        if agents.is_empty() {
            return None;
        }

        if agents.iter().all(|agent| self.allowed(agent)) {
            let text = format!("off for {} on this thread · you allowed it", agents.join(", "));

            return Some(StartLine::new(Step::Sandbox, Mark::Done, text, Vec::new()));
        }

        let text = format!(
            "off: {} could read {}",
            agents.join(", "),
            counted(self.task_space.spaces.len(), "space")
        );

        Some(StartLine::new(Step::Sandbox, Mark::Open, text, vec![Way::Allow]))
    }

    fn login_lines(&self) -> Vec<StartLine> {
        let Some(id) = self.thread_space() else {
            let warning = self.login_warning();
            let line = |text| StartLine::new(Step::Login(""), Mark::Note, text, Vec::new());

            return warning.map(line).into_iter().collect();
        };

        let spaces = &self.task_space.spaces;
        let Some(space) = spaces.iter().find(|space| space.id == id) else {
            return Vec::new();
        };

        let has = |provider: &str| {
            let mut keys = space.subscriptions.iter();

            keys.any(|key| accounts::harness_of_key(key) == provider)
        };

        let mut missing: Vec<&'static str> = self
            .task_agents()
            .iter()
            .filter_map(|agent| accounts::provider(accounts::harness_of_key(&agent.harness)))
            .filter(|provider| !has(provider))
            .collect();

        missing.sort_unstable();
        missing.dedup();

        missing
            .into_iter()
            .map(|provider| no_login_line(provider, space, spaces))
            .collect()
    }

    fn branch_line(&self, target: &Result<Target, String>) -> Option<StartLine> {
        let open = |text: String, ways: Vec<Way>| Some(StartLine::new(Step::Branch, Mark::Open, text, ways));
        let other = || vec![Way::GoTo(Field::Title), Way::GoTo(Field::Where)];

        match target {
            Err(error) => open(error.clone(), vec![Way::GoTo(Field::Title)]),
            Ok(Target::Branch(branch)) => {
                let path = crate::domain::threads::worktree_path(self.cfg.repo.as_deref()?, branch);

                path.exists()
                    .then(|| open(format!("{} exists", tilde(&path)), other()))
                    .flatten()
            }
            Ok(Target::NewBranch(branch)) if self.repository.wheres.contains(&Where::Branch(branch.clone())) => {
                open(format!("{branch} exists"), other())
            }
            Ok(
                target @ Target::Checkout {
                    branch,
                    switch: true,
                    stash: false,
                },
            ) => self.switch_line(target, branch),
            Ok(_) => None,
        }
    }

    /// The switch to BRANCH would overwrite local changes: the files, the ways around it.
    fn switch_line(&self, target: &Target, branch: &str) -> Option<StartLine> {
        let files = self.files_in_the_way(target);
        if files.is_empty() {
            return None;
        }

        let text = format!("{branch}: git would lose local changes in {}", named_files(&files));
        let ways = vec![Way::StashSwitch, Way::OwnWorktree, Way::CurrentBranch];

        Some(StartLine {
            files,
            ..StartLine::new(Step::Branch, Mark::Failed, text, ways)
        })
    }

    /// The local changes a switch to TARGET would overwrite: as git said on the failed start, else
    /// as the last check found them.
    fn files_in_the_way(&self, target: &Target) -> Vec<String> {
        let failed = self.compose.start.failed.as_ref();
        if let Some(failed) = failed.filter(|failed| failed.target == *target && !failed.files.is_empty()) {
            return failed.files.clone();
        }

        self.start_checked().map_or_default(|checked| checked.blocked.clone())
    }

    fn failed_line(&self, target: &Target) -> Option<StartLine> {
        let failed = self.compose.start.failed.as_ref()?;
        if failed.target != *target || !failed.files.is_empty() {
            return None;
        }

        let field = if self.repository.wheres.is_empty() {
            Field::Repo
        } else {
            Field::Where
        };

        Some(StartLine::new(
            Step::Failed,
            Mark::Failed,
            failed.reason.clone(),
            vec![Way::GoTo(field)],
        ))
    }

    /// Another open thread works in the checkout of TARGET.
    fn shared_line(&self, target: &Target) -> Option<StartLine> {
        let repo = self.cfg.repo.as_ref()?.display().to_string();

        let dir = match target {
            Target::Worktree { path, .. } => path,
            Target::Checkout { branch, .. } => self.repository.checkouts.get(branch).unwrap_or(&repo),
            Target::NewBranch(_) => &repo,
            _ => return None,
        };

        let titles: Vec<&str> = self
            .thread_list
            .worktrees
            .iter()
            .flatten()
            .filter(|worktree| worktree.path == *dir)
            .filter_map(|worktree| worktree.thread.as_ref())
            .filter(|thread| thread.state == "open")
            .map(|thread| thread.title.as_str())
            .collect();

        let text = match titles.as_slice() {
            [] => return None,
            [title] => format!("\"{title}\" works here too"),
            [title, rest @ ..] => format!("\"{title}\" and {} more work here too", rest.len()),
        };

        Some(StartLine::new(Step::Shared, Mark::Note, text, vec![Way::OwnWorktree]))
    }

    fn stash_line(&self) -> Option<StartLine> {
        let Checked { waiting, .. } = self.start_checked()?;
        let (commit, files) = waiting.as_ref()?;

        let text = format!(
            "{} of {} wait since a start: {}",
            counted(files.len(), "file"),
            self.repository.repo_branch,
            named_files(files)
        );

        Some(StartLine {
            files: files.clone(),
            ..StartLine::new(Step::Stash, Mark::Note, text, vec![Way::PutBack(commit.clone())])
        })
    }

    fn where_line(&self, target: &Result<Target, String>) -> StartLine {
        let place = match target {
            Ok(Target::Worktree { branch, .. }) if !branch.is_empty() => format!("stays on {branch}"),
            Ok(Target::Checkout { branch, stash, .. }) if *stash => {
                format!("switches to {branch}, local changes → stash")
            }
            Ok(Target::Checkout {
                branch, switch: true, ..
            }) => format!("switches to {branch}"),
            Ok(Target::Checkout { branch, .. }) => format!("works on {branch}"),
            Ok(Target::Branch(branch)) => format!("new worktree on {branch}"),
            Ok(Target::NewBranch(branch)) => format!("new branch {branch}"),
            Err(_) => "new branch from the title".into(),
            Ok(_) => self.where_text(),
        };

        let mut parts: Vec<String> = Vec::new();

        if self.cfg.repo.is_some() {
            parts.push(self.repo_text());
        }

        if let Some(space) = self.task_space.found.as_deref() {
            parts.push(self.task_space.name_of(space));
        }

        parts.push(place);

        let mut ways = vec![Way::GoTo(Field::Repo)];

        if !self.repository.wheres.is_empty() {
            ways.push(Way::GoTo(Field::Where));
        }

        StartLine::new(Step::Where, Mark::Done, parts.join(" · "), ways)
    }

    fn runs_on_line(&self) -> StartLine {
        let tier = self.task_tier();
        let mut text = tier.label();

        if let Some(device) = devices::list(&tier, &[]).into_iter().find(|device| device.tier == tier) {
            text = format!("{}, {}", device.name, device.detail);
        }

        if tier != Tier::Off {
            text.push_str(" · ");
            text.push_str(&self.applied_access().summary());
        }

        StartLine::new(Step::RunsOn, Mark::Done, text, vec![Way::GoTo(Field::Access)])
    }
}

/// FILES by name, the first 3: `a, b, c +2`.
fn named_files(files: &[String]) -> String {
    let named = files[..files.len().min(3)].join(", ");

    match files.len().saturating_sub(3) {
        0 => named,
        more => format!("{named} +{more}"),
    }
}

/// SPACE has 0 subscription of PROVIDER: the accounts 0 space of SPACES has, a new sign-in.
fn no_login_line(provider: &'static str, space: &spaces::Space, spaces: &[spaces::Space]) -> StartLine {
    let mut ways: Vec<Way> = spaces::free_accounts(provider, spaces, &spaces::accounts())
        .into_iter()
        .map(Way::Join)
        .collect();

    ways.push(Way::SignIn(provider));

    StartLine::new(
        Step::Login(provider),
        Mark::Open,
        format!("0 {provider} subscription in {} · pick 1", space.name),
        ways,
    )
}

#[cfg(test)]
#[path = "start_screen_start_lines_tests.rs"]
mod tests;
