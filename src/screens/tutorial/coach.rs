use super::{CHORE, Coach, Event, Kind, LOCAL, Member, Path, Place, REPO_EVERY, Task, make_quests, mock_merged};
use crate::screens::start_screen::FormPeek;
use crate::screens::thread_view::Pane;

impl Coach {
    pub(crate) fn new(crew: &[Member]) -> Coach {
        let by = |role: &str| {
            crew.iter()
                .find(|member| member.role == role)
                .map(|member| member.name.clone())
        };

        let reviewer = by("reviewer");

        let crew_tasks = if reviewer.is_some() {
            vec![Task::Mention, Task::Watch]
        } else {
            vec![Task::Mention]
        };

        let quests = make_quests(crew_tasks);

        Coach {
            quests,
            done: Vec::new(),
            lead: crew.first().map_or_default(|member| member.name.clone()),
            builder: by("builder").unwrap_or_default(),
            reviewer,
            owner_msgs: 0,
            fixed: false,
            pane: Pane::default(),
            place: Place::default(),
            form: FormPeek::default(),
            repo_at: None,
        }
    }
    pub(super) fn order(&self) -> Vec<Task> {
        self.quests
            .iter()
            .flat_map(|quest| quest.tasks.iter().copied())
            .collect()
    }
    /// The next task (None: all done).
    pub(crate) fn current(&self) -> Option<Task> {
        self.order().into_iter().find(|task| !self.done.contains(task))
    }
    pub(crate) fn is_done(&self, task: Task) -> bool {
        self.done.contains(&task)
    }
    /// The quest of the next task (None: all done).
    pub(crate) fn quest(&self) -> Option<usize> {
        let cur = self.current()?;

        self.quests.iter().position(|quest| quest.tasks.contains(&cur))
    }
    /// Every task of the basics done.
    pub(crate) fn basics_done(&self) -> bool {
        self.quests
            .iter()
            .filter(|quest| !quest.advanced)
            .flat_map(|quest| &quest.tasks)
            .all(|task| self.done.contains(task))
    }
    /// The owner may leave as done: the basics done (the advanced quests are optional).
    pub(crate) fn finished(&self) -> bool {
        self.basics_done()
    }
    /// The basics done, 0 advanced task yet: the stop offer shows.
    pub(crate) fn at_stop(&self) -> bool {
        self.basics_done()
            && !self
                .quests
                .iter()
                .filter(|quest| quest.advanced)
                .flat_map(|quest| &quest.tasks)
                .any(|task| self.done.contains(task))
    }
    /// Task T done, and every task before it (a skipped one never blocks). true: a change.
    pub(crate) fn reach(&mut self, task: Task) -> bool {
        reach_task(self, task)
    }
    /// New events of a task. true: a change.
    pub(crate) fn see(&mut self, events: &[Event]) -> bool {
        observe_events(self, events)
    }
    /// T done (+ the tasks before it) once AFTER is done: an advanced task done out of order.
    pub(super) fn reach_from(&mut self, task: Task, after: Task) -> bool {
        if self.is_done(after) { self.reach(task) } else { false }
    }
    /// The view's state. true: a change.
    pub(crate) fn see_view(&mut self, peek: &crate::screens::thread_view::Peek) -> bool {
        let mut moved = false;

        match peek.pane {
            crate::screens::thread_view::Pane::Files => moved |= self.tick(Task::Attach),
            crate::screens::thread_view::Pane::Changes => moved |= self.tick(Task::Changes),
            crate::screens::thread_view::Pane::Merge => moved |= self.tick(Task::MergeView),
            crate::screens::thread_view::Pane::Code | crate::screens::thread_view::Pane::Chat => {}
        }

        if peek.ide {
            moved |= self.tick(Task::Ide);
        }

        if peek.menu {
            moved |= self.tick(Task::Menu) || self.tick(Task::Menu2);
        }

        moved
    }
    /// The repo's git state, while a task waits on it (max. 1 read per `REPO_EVERY`). True: a change.
    pub(crate) fn see_repo(&mut self, repo: &Path) -> bool {
        let Some(task) = self.current().filter(|task| {
            matches!(
                task,
                Task::Changes | Task::Ide | Task::Stage | Task::Commit | Task::Merged
            )
        }) else {
            return false;
        };

        if self.repo_at.is_some_and(|at| at.elapsed() < REPO_EVERY) {
            return false;
        }

        self.repo_at = Some(std::time::Instant::now());

        let out = |args: &[&str]| crate::infra::git::stdout(repo, args).unwrap_or_default();

        if task == Task::Merged {
            return mock_merged(repo) && self.tick(Task::Merged);
        }

        // a commit: every task of the quest before it counts as done
        if out(&["rev-list", "--count", "HEAD"]).trim().parse::<u32>().unwrap_or(0) > 1 {
            return self.reach(Task::Commit);
        }

        // the change stashed, discarded or never made: 0 file to stage, so it is made again
        if out(&["diff", "HEAD", "--name-only", "--", "hello.md"]).is_empty() {
            let _ = std::fs::write(repo.join("hello.md"), "hi crew.\nwelcome aboard.\n");
        }

        let staged = !out(&["diff", "--cached", "--name-only", "--", "hello.md"]).is_empty();

        match task {
            Task::Stage if staged => self.tick(Task::Stage),
            Task::Commit if !staged => {
                self.done.retain(|done| *done != Task::Stage);
                true
            }
            _ => false,
        }
    }
    /// The new-thread form's state: agent and sequence count as long as they are picked. true: a change.
    pub(super) fn see_form(&mut self, form: FormPeek) -> bool {
        if self.form == form {
            return false;
        }

        self.form = form;

        if !matches!(self.current(), Some(Task::Agent | Task::Sequence | Task::Start)) {
            return true;
        }

        self.done.retain(|done| !matches!(done, Task::Agent | Task::Sequence));

        let picks = &self.form.picks;
        let chore = |name: &String| self.form.sequences.get(name).is_some_and(|slug| slug == CHORE);

        if picks.iter().any(chore) {
            self.reach(Task::Sequence);
        } else if !picks.is_empty() {
            self.reach(Task::Agent);
        }

        true
    }
    /// F9: the current task as done, with those that only follow from it. true: a change.
    pub(super) fn skip(&mut self) -> bool {
        let Some(task) = self.current() else {
            return false;
        };

        let last = match task {
            Task::Leave => return false,
            Task::Send => Task::Attach,
            Task::Mention if self.reviewer.is_some() => Task::Watch,
            Task::Stage => Task::Commit,
            Task::Sub => Task::SubDone,
            Task::AskPr | Task::MergeView => Task::Merged,
            Task::Menu2 | Task::New | Task::Agent | Task::Sequence | Task::Start => Task::SequenceRun,
            Task::Local => Task::LocalDone,
            other => other,
        };

        self.reach(last)
    }
    /// The quests' thread is a new one: a quest that needs it starts over.
    pub(super) fn restart_quest(&mut self) {
        if self.is_done(Task::Merged) {
            return;
        }

        if let Some(i) = self.quest() {
            let tasks = &self.quests[i].tasks;

            self.done.retain(|done| !tasks.contains(done));
        }

        self.fixed = false;
        self.owner_msgs = usize::from(self.is_done(Task::Send));
    }
}

fn reach_task(coach: &mut Coach, task: Task) -> bool {
    if coach.done.contains(&task) {
        return false;
    }

    for step in coach.order() {
        if !coach.done.contains(&step) {
            coach.done.push(step);
        }

        if step == task {
            break;
        }
    }

    true
}

fn observe_events(coach: &mut Coach, events: &[Event]) -> bool {
    let mut moved = false;

    for event in events {
        observe_event(coach, &mut moved, event);
    }

    moved
}

fn observe_event(coach: &mut Coach, moved: &mut bool, event: &Event) {
    match &event.kind {
        Kind::Prompt { from, to, text } if from == "owner" => {
            observe_prompt(coach, moved, to, text);
        }
        Kind::Prompt { from, to, .. }
            if *from == coach.builder && coach.reviewer.as_ref().is_some_and(|reviewer| to.contains(reviewer)) =>
        {
            coach.fixed = true;
        }
        Kind::TurnEnd { .. } if coach.fixed && event.agent.is_some() && event.agent == coach.reviewer => {
            *moved |= coach.tick(Task::Watch);
        }
        Kind::SubThread { state, .. } if state == "running" => {
            *moved |= coach.reach_from(Task::Sub, Task::Commit);
        }
        Kind::SubThread { state, .. } if matches!(state.as_str(), "done" | "failed" | "stopped") => {
            *moved |= coach.tick(Task::SubDone);
        }
        Kind::Text { text } if event.agent.is_some() && text.contains("/pull/") => {
            *moved |= coach.reach_from(Task::AskPr, Task::Commit);
        }
        // clear: the owner took the sequence off
        Kind::Sequence { op, .. } if matches!(op.as_str(), "finished" | "clear") => {
            *moved |= coach.tick(Task::SequenceRun);
        }
        Kind::Text { .. } if event.agent.as_deref() == Some(LOCAL) => *moved |= coach.tick(Task::LocalDone),
        _ => {}
    }
}

fn observe_prompt(coach: &mut Coach, moved: &mut bool, to: &[String], text: &str) {
    coach.owner_msgs += 1;
    let to_reviewer = coach
        .reviewer
        .as_ref()
        .is_some_and(|reviewer| to.contains(reviewer) || text.contains(&format!("@{reviewer}")));

    *moved |= coach.tick(Task::Send);

    if to.iter().any(|name| name == LOCAL) || text.contains(&format!("@{LOCAL}")) {
        *moved |= coach.tick(Task::Local);
    }

    if to_reviewer || (coach.reviewer.is_none() && coach.owner_msgs >= 2) {
        // the files view skipped: the mention counts all the same
        if coach.current() == Some(Task::Attach) {
            *moved |= coach.reach(Task::Attach);
        }

        *moved |= coach.tick(Task::Mention);
    }
}
