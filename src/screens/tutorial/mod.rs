//! The setup tutorial: real threads and the real thread view in a sandbox, scripted agents (0 tokens), a quest panel.

pub(crate) mod wizard;

use std::collections::HashMap;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};
use ratatui::{Terminal, TerminalOptions, Viewport};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::engine::store::{self, Event, Kind};
use crate::ui::theme;

/// An agent of the tutorial: the wizard's crew member.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Member {
    pub name: String,
    pub role: String,
    pub harness: String,
    pub avatar: String,
    pub color: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Spec {
    pub dry: bool,
    pub crew: Vec<Member>,
}

/// Exit codes of `codehead tutorial`.
pub(crate) const DONE: i32 = 0;
pub(crate) const BACK: i32 = 10;
pub(crate) const QUIT: i32 = 130;

/// The widest view: narrower than the split (changes + chat), so the changes tab is a tab.
const VIEW_MAX: u16 = 130;
/// The quest panel: a 3rd of the width, within these; under `PANEL_FROM` columns: the task on the top row instead.
const PANEL_MIN: u16 = 40;
const PANEL_MAX: u16 = 60;
const PANEL_FROM: u16 = 100;
/// Under this size: the tutorial asks for a bigger window first.
pub(crate) const MIN_W: u16 = 130;
pub(crate) const MIN_H: u16 = 34;
/// The 1st prompt, ready in the input: the style guide attached as a paste.
pub(crate) const TASK: &str = "make hello.md say hi to the crew. style: [Pasted text #1 +3 lines]";
/// The attachment's marker in TASK.
const MARKER: &str = "[Pasted text #1 +3 lines]";
/// The attachment: a style guide (the reviewer's nit follows its last rule).
const STYLE: &str = "- lower case\n- 1 line per idea\n- a newline at the end\n";
/// The mock PR's link, as the lead posts it.
const PR_URL: &str = "https://github.com/crew/hello/pull/7";
/// The seeded 2nd thread.
const SEEDED: &str = "fix the readme";
/// The new thread's prompt, ready in the form.
const SEQUENCE_TASK: &str = "add a line on sequences to hello.md";
/// The sequence of the new thread: 3 steps, 0 owner gate.
const CHORE: &str = "chore";
/// The agent on a local model (`OpenCode` + Ollama), next to the crew.
pub(crate) const LOCAL: &str = "local";
/// Its model, as `OpenCode` names it.
pub(crate) const LOCAL_MODEL: &str = "ollama/qwen3-coder:30b";

/// 1 task of a quest: done when the owner did it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Task {
    /// The 1st owner message.
    Send,
    /// The files view open (a click on the message's attachment).
    Attach,
    /// An owner message to the reviewer (solo: a 2nd owner message), a #shortcut in it.
    Mention,
    /// The reviewer approves after the builder's fix.
    Watch,
    /// The changes tab open.
    Changes,
    /// A line opened from the changes view, in the code tab.
    Ide,
    /// hello.md staged.
    Stage,
    /// A commit of the owner.
    Commit,
    /// A sub-thread started (`>sub`).
    Sub,
    /// The sub-thread's result back.
    SubDone,
    /// An agent posted the PR link.
    AskPr,
    /// The merge view open.
    MergeView,
    /// The mock PR merged.
    Merged,
    /// The quick modal open (alt+m).
    Menu,
    /// The seeded thread open.
    Switch,
    /// The quick modal open again.
    Menu2,
    /// The new-thread form open (n in the quick modal).
    New,
    /// An agent picked in the form.
    Agent,
    /// The sequence `CHORE` picked for a picked agent.
    Sequence,
    /// The new thread started.
    Start,
    /// The sequence finished.
    SequenceRun,
    /// An owner message to the agent on a local model (`@local`).
    Local,
    /// Its answer.
    LocalDone,
    /// esc esc.
    Leave,
}

pub(crate) struct Quest {
    pub title: &'static str,
    pub tasks: Vec<Task>,
    /// The concept: what it is, when to use it (short lines of the docs).
    pub about: &'static [&'static str],
    /// Its docs page (under DOCS).
    pub doc: &'static str,
    /// After the basics: the owner can stop before it.
    pub advanced: bool,
}

/// The docs root of the quests' links.
const DOCS: &str = "codehead.sh/docs/";

pub(crate) struct Coach {
    pub quests: Vec<Quest>,
    done: Vec<Task>,
    lead: String,
    builder: String,
    reviewer: Option<String>,
    owner_msgs: usize,
    fixed: bool,
    /// Where the owner is: the steps start from there.
    pane: crate::screens::thread_view::Pane,
    place: Place,
    form: crate::screens::start_screen::FormPeek,
    /// The last read of the repo (staged, commits, the merge marker): max. 1 per `REPO_EVERY`.
    repo_at: Option<std::time::Instant>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Place {
    /// The tutorial's thread.
    #[default]
    Main,
    /// Another thread.
    Other,
    /// The new-thread form.
    Form,
}

/// How often the coach reads the repo's git state.
const REPO_EVERY: Duration = Duration::from_millis(700);

/// How the new-thread form ended.
enum Form {
    /// The new thread (its id), a note for the owner.
    Started(String, Option<String>),
    /// esc esc, or the form closed.
    Back,
    /// ctrl+c ctrl+c.
    Quit,
}

/// The script's pace: slow enough to follow each step on screen.
const WORD: Duration = Duration::from_millis(70);
const TOOL: Duration = Duration::from_millis(1200);
const THINK: Duration = Duration::from_millis(1200);
/// Between 2 sequence steps: the sequence bar's move stays visible.
const STEP: Duration = Duration::from_millis(1500);

struct Agent {
    out: io::Stdout,
    session: String,
    cwd: PathBuf,
    me: String,
    thread: String,
    next: u64,
}

#[cfg(test)]
#[path = "tutorial_tests.rs"]
mod tests;

use crate::infra::tutorial::{git_out, mock_merged};

#[cfg(test)]
use crate::infra::tutorial::{mock_diff, mock_pr, mock_run};

mod tick;
mod updates;

mod coach;

mod steps;

mod repair;

mod sandbox;

use sandbox::{run_dir, sandbox, sandbox_root, style_path, sweep};

mod layout;

use layout::{layout, size, size_gate, wipe, wrap};

mod panel;

use panel::chrome;

pub(crate) mod view;

pub(crate) use view::run;

mod form;

use form::{new_thread, start_thread};

mod scenario;

use scenario::headless;

mod agents;

pub(crate) use agents::agent;

mod quests;
use quests::make_quests;

#[cfg(test)]
use agents::{asks_pr, step_of};
