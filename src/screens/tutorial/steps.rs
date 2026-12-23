//! What the owner does for a task: its title, then each key press on its own row.

use super::{CHORE, Coach, LOCAL, MARKER, Place, SEEDED, Task};
use crate::screens::thread_view::Pane;

/// The keys of a step whose text is typed as it stands.
pub(super) const TYPE: &str = "type";

/// 1 row of the guide.
pub(super) struct Step {
    pub keys: &'static str,
    pub what: String,
}

fn step(keys: &'static str, what: impl Into<String>) -> Step {
    Step {
        keys,
        what: what.into(),
    }
}

impl Coach {
    /// TASK in a few words. Empty: a task this crew does not have.
    pub(crate) fn title(&self, task: Task) -> String {
        let (lead, builder) = (&self.lead, &self.builder);

        match (task, &self.reviewer) {
            (Task::Send, _) => format!("send the task to {lead}"),
            (Task::Attach, _) => "look at the file attached to your message".into(),
            (Task::Mention, Some(reviewer)) => format!("call {reviewer} in for a review"),
            (Task::Mention, None) => format!("ask {lead} for more, with a shortcut"),
            (Task::Watch, Some(reviewer)) => format!("watch {reviewer} and {builder} work it out"),
            (Task::Watch, None) => String::new(),
            (Task::Changes, _) => "see what changed".into(),
            (Task::Ide, _) => "open a line of hello.md in the code tab".into(),
            (Task::Stage, _) => "back in the changes view, stage hello.md".into(),
            (Task::Commit, _) => "commit hello.md".into(),
            (Task::Sub, _) => "ask a side question in a sub-thread".into(),
            (Task::SubDone, _) => "wait for the sub-thread's result".into(),
            (Task::AskPr, _) => format!("ask {lead} for a pull request"),
            (Task::MergeView, _) => "see the PR in the merge view".into(),
            (Task::Merged, _) => "merge the PR".into(),
            (Task::Menu, _) => "open the quick modal".into(),
            (Task::Switch, _) => format!("open the thread \"{SEEDED}\""),
            (Task::Menu2, _) => "open the quick modal again".into(),
            (Task::New, _) => "open the new-thread form".into(),
            (Task::Agent, _) => "pick an agent".into(),
            (Task::Sequence, _) => format!("give it the sequence \"{CHORE}\""),
            (Task::Start, _) => "start the thread".into(),
            (Task::SequenceRun, _) => "watch the sequence bar: 3 steps".into(),
            (Task::Local, _) => "ask the agent on a local model".into(),
            (Task::LocalDone, _) => format!("read {LOCAL}'s answer: OpenCode + Ollama"),
            (Task::Leave, _) => "done. leave the tutorial".into(),
        }
    }

    /// The steps of the current task from where the owner is now. In the wrong place: the way back only.
    pub(super) fn steps(&self) -> Vec<Step> {
        let Some(task) = self.current() else {
            return Vec::new();
        };

        let back = self.way_back(task);

        if back.is_empty() { self.task_steps(task) } else { back }
    }

    /// What is wrong with the owner's pick, if it is not what the task needs.
    pub(super) fn hint(&self) -> Option<String> {
        if self.place != Place::Form || self.current() != Some(Task::Sequence) {
            return None;
        }

        let (agent, slug) = self
            .form
            .sequences
            .iter()
            .find(|(agent, slug)| !slug.is_empty() && self.form.picks.contains(agent))?;

        Some(format!(
            "{agent} has the sequence \"{slug}\": this quest needs \"{CHORE}\"."
        ))
    }

    fn way_back(&self, task: Task) -> Vec<Step> {
        let form_task = matches!(task, Task::Agent | Task::Sequence | Task::Start);

        match self.place {
            Place::Form if !form_task => vec![step("esc esc", "leave this form: back to your thread")],
            Place::Main | Place::Other if form_task => vec![
                step("alt+m", "open the quick modal"),
                step("n", "open the new-thread form again"),
            ],
            Place::Other if !self.is_done(Task::Merged) => {
                vec![step("esc esc", "back to the tutorial's thread: this quest is there")]
            }
            _ => Vec::new(),
        }
    }

    fn task_steps(&self, task: Task) -> Vec<Step> {
        match task {
            Task::Send | Task::Attach | Task::Mention | Task::Watch => self.crew_steps(task),
            Task::Changes | Task::Ide | Task::Stage | Task::Commit => self.changes_steps(task),
            Task::Sub | Task::SubDone | Task::AskPr | Task::MergeView | Task::Merged => self.ship_steps(task),
            Task::Agent | Task::Sequence | Task::Start => self.form_steps(task),
            _ => self.thread_steps(task),
        }
    }

    fn crew_steps(&self, task: Task) -> Vec<Step> {
        match task {
            Task::Send => self.with_view(
                Pane::Chat,
                "open the chat",
                vec![step("ctrl+enter", "send the text in the prompt (empty? type any task)")],
            ),
            Task::Attach => vec![
                step("click", format!("{MARKER} in your message")),
                step(Pane::Files.f_key(), "or: open the files view by key"),
            ],
            Task::Mention => self.message(&match &self.reviewer {
                Some(reviewer) => format!("@{reviewer} #review"),
                None => format!("@{} #polish", self.lead),
            }),
            _ => {
                let reviewer = self.reviewer.as_deref().unwrap_or(&self.lead);

                self.with_view(
                    Pane::Chat,
                    "open the chat",
                    vec![
                        step("wait", "they write to each other in the chat"),
                        step("stopped?", format!("send @{reviewer} #review again")),
                    ],
                )
            }
        }
    }

    fn changes_steps(&self, task: Task) -> Vec<Step> {
        let steps = match task {
            Task::Changes => return vec![step(Pane::Changes.f_key(), "open the changes view")],
            Task::Ide => vec![
                step("j k", "go to the changed lines of hello.md"),
                step("e", "open the line: it jumps to the code tab"),
            ],
            Task::Stage => vec![
                step("←", "go to the file list on the left"),
                step("↑ ↓", "go to hello.md (not README.md: other work)"),
                step("space", "select hello.md"),
                step("s", "stage the selected file"),
            ],
            _ => vec![
                step("m", "go to the commit message"),
                step(TYPE, "hello.md says hi to the crew"),
                step("ctrl+enter", "commit"),
            ],
        };

        self.with_view(Pane::Changes, "switch back to the changes view", steps)
    }

    fn ship_steps(&self, task: Task) -> Vec<Step> {
        let side = self.reviewer.as_deref().unwrap_or(&self.lead);

        match task {
            Task::Sub => self.message(&format!(">sub @{side} does README.md need a change?")),
            Task::SubDone => vec![step("wait", "the result comes back into the chat")],
            Task::AskPr => self.message(&format!("@{} open a PR", self.lead)),
            Task::MergeView => vec![step(Pane::Merge.f_key(), "open the merge view")],
            _ => self.with_view(
                Pane::Merge,
                "open the merge view",
                vec![
                    step("↑ ↓", "go to the row with \"open\" and \"merge\""),
                    step("→", "go to the button \"merge\""),
                    step("enter", "ask for the merge"),
                    step("enter", "once more: say yes"),
                    step("r", "0 pull requests there? read again"),
                ],
            ),
        }
    }

    fn form_steps(&self, task: Task) -> Vec<Step> {
        if self.form.menu {
            return vec![
                step("↑ ↓", format!("go to \"{CHORE}\" (or press c)")),
                step("enter", "its steps open on the right"),
                step("enter", "once more: take it, from step 1"),
            ];
        }

        if task == Task::Start {
            return vec![step("ctrl+enter", "start the thread")];
        }

        if !self.form.on_agents {
            return vec![step("click", "an agent in the list \"agents\"")];
        }

        if task == Task::Agent {
            return vec![
                step("↑ ↓", "go to an agent"),
                step("space", "pick it: its card gets a mark"),
            ];
        }

        vec![
            step("↑ ↓", "go to the agent you picked"),
            step("ctrl+.", "open its actions"),
            step("f", "open its sequences"),
            step("enter", format!("on \"{CHORE}\", then enter again: from step 1")),
        ]
    }

    fn thread_steps(&self, task: Task) -> Vec<Step> {
        match task {
            Task::Menu | Task::Menu2 => vec![step("alt+m", "open the quick modal")],
            Task::Switch => vec![
                step("esc", "close the quick modal"),
                step("alt+t", "open the threads popup"),
                step("↑ ↓", format!("go to \"{SEEDED}\"")),
                step("enter", "open it"),
            ],
            Task::New => vec![
                step("n", "in the quick modal: new thread"),
                step("alt+m", "modal closed? open it first"),
            ],
            Task::SequenceRun => vec![
                step("wait", "the bar above the prompt moves on by itself"),
                step("stopped?", "send: go on"),
            ],
            Task::Local => self.message(&format!("@{LOCAL} what runs you?")),
            Task::LocalDone => vec![step("wait", "it answers in the chat")],
            _ => vec![step("esc esc", "leave the tutorial")],
        }
    }

    /// TEXT sent from the chat.
    fn message(&self, text: &str) -> Vec<Step> {
        self.with_view(
            Pane::Chat,
            "go to the chat",
            vec![step(TYPE, text), step("ctrl+enter", "send it")],
        )
    }

    /// STEPS, the key of the view PANE first while another view is open.
    fn with_view(&self, pane: Pane, what: &str, mut steps: Vec<Step>) -> Vec<Step> {
        // the code tab is the chat until a file is open in its editor
        let chat =
            pane == Pane::Chat && self.pane == Pane::Code && (!self.is_done(Task::Ide) || self.place == Place::Other);

        if self.pane != pane && !chat {
            steps.insert(0, step(pane.f_key(), what));
        }

        steps
    }
}

#[cfg(test)]
#[path = "tutorial_steps_tests.rs"]
mod tests;
