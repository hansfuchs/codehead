use super::{Agent, AgentForm, HashMap, Line, PathBuf, Rect, Worktree};

pub(crate) struct Config {
    pub notes: PathBuf,
    pub repo: Option<PathBuf>,
    pub cwd: PathBuf,
    /// Agents preselected for a new thread (-a, comma-separated).
    pub picks: Vec<String>,
    pub branch: Option<String>,
    pub prefix: String,
    pub copy_mode: bool,
    pub logs: PathBuf,
    /// Dir of the task drafts.
    pub drafts: PathBuf,
    /// The spaces dir. None: 0 spaces (the tests, the tutorial).
    pub spaces: Option<PathBuf>,
}

/// Where the new thread works.
#[derive(Clone, Debug)]
pub(crate) enum Target {
    /// New worktree on this branch.
    Branch(String),
    /// Existing branch: the checkout that has it. Else the main checkout: SWITCH → `git switch`
    /// to it first (STASH: a switch that local changes block → `git stash`, then again), else as is.
    Checkout { branch: String, switch: bool, stash: bool },
    /// New branch in the main checkout (git switch -c), 0 worktrees.
    NewBranch(String),
    /// Existing worktree without a thread.
    Worktree { path: String, branch: String },
    /// No git repo: the current directory itself.
    InPlace,
    /// Dir of a Claude Code session, in place.
    Dir(String),
}

pub(crate) enum Outcome {
    Quit,
    Copy(Vec<PathBuf>),
    /// AGENTS: first starts the thread, the others join it.
    /// CLONE: a home repo to clone first (url, path).
    /// SEQUENCE: the slug of the sequence the thread follows, the step it starts at.
    /// SEQUENCES: (agent, sequence slug, start step) per agent with a sequence.
    /// `TITLE_SET`: the owner wrote the title.
    New {
        message: String,
        target: Target,
        agents: Vec<String>,
        clone: Option<(String, PathBuf)>,
        sequences: Vec<(String, String, usize)>,
        title_set: bool,
        /// The thread's own sandbox access (empty: the settings' defaults).
        access: Box<crate::domain::sandbox_access::Access>,
        /// The tracker issue the task comes from: the start attaches it to the thread's chain.
        issue: Option<Box<crate::domain::issues::Pick>>,
        /// The owner's device (None: the settings' tier).
        device: Option<Box<crate::infra::sandbox::Tier>>,
        /// The space of the thread (None: 0 space).
        space: Option<String>,
    },
    Resume(Box<Worktree>),
}

/// The plain terminal for: $EDITOR on a note or the compose prompt, a harness CLI sign-in to
/// an MCP server, the browser sign-in of a subscription account.
pub(crate) enum Suspend {
    Note(PathBuf),
    Prompt,
    Login(crate::features::settings::mcp_tab::Login),
    SignIn { provider: String, name: String },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Tab {
    /// The editor of the start dir's checkout over the whole body, 0 LLM (`code_tab.rs`).
    Code,
    /// The compose screen (`Screen::Compose`).
    New,
    /// Sub-screen of task: enter on the notes field.
    Notes,
    /// The owner's pull requests (mergetab.rs).
    Merge,
    /// The settings with their agents sub-tab open (`settings_sequences.rs`).
    Agents,
    /// The settings with their sequences sub-tab open (`settings_sequences.rs`).
    Sequences,
    Settings,
}

impl Tab {
    // 0 wrap: → on the last tab must not land in the editor
    pub(super) fn next(self) -> Tab {
        match self {
            Tab::Code => Tab::New,
            Tab::New | Tab::Notes => Tab::Merge,
            Tab::Merge | Tab::Agents | Tab::Sequences | Tab::Settings => Tab::Settings,
        }
    }
    pub(super) fn prev(self) -> Tab {
        match self {
            Tab::Code | Tab::New | Tab::Notes => Tab::Code,
            Tab::Merge => Tab::New,
            Tab::Agents | Tab::Sequences | Tab::Settings => Tab::Merge,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Screen {
    Pick,
    Compose,
}

/// Where a new task works (git repo only), the "where" row of the task screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Where {
    /// The branch of the current directory's checkout: works there, 0 checkout.
    Current,
    Branch(String),
    NewBranch,
    NewWorktree,
}

/// The open where dropdown: cursor (a row of [`App::where_rows`]), 1st row in view, typed filter.
#[derive(Default)]
pub(super) struct WhereMenu {
    pub(super) cursor: usize,
    pub(super) offset: usize,
    pub(super) query: String,
}

/// The open sequence dropdown of AGENT's card: the sequences (0: 0 sequence, I: the I-th sequence), the 2nd
/// dropdown of the sequence under the cursor: its steps (the step the agent starts at).
#[derive(Default)]
pub(super) struct SequenceMenu {
    pub(super) agent: String,
    pub(super) cursor: usize,
    pub(super) offset: usize,
    /// The steps dropdown: cursor, 1st row in view.
    pub(super) sub: Option<(usize, usize)>,
}

/// The where row's choices for a repo: the choices, branches checked out elsewhere, the repo's
/// branch, the branch and top dir of the current directory.
#[derive(Default)]
pub(super) struct Choices {
    pub(super) wheres: Vec<Where>,
    pub(super) checkouts: HashMap<String, String>,
    pub(super) repo_branch: String,
    pub(super) here_branch: String,
    pub(super) here_dir: String,
}

/// A region of the start screen: tab / shift+tab walk them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Region {
    /// The main tabs row.
    Tabs,
    /// The settings' sub-tabs row.
    SubTabs,
    /// The new-thread sidebar (a wide screen): its devices and agents.
    Sidebar,
    Content,
    /// The PR right of the list as a sidebar (merge tab; 0 sidebar: the PR is the content).
    Detail,
    /// The prompt under a PR (merge tab).
    Input,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    /// The drafts row above the prompt: "view drafts (n)" (only with 1+ drafts), "save as draft".
    Drafts,
    Title,
    /// The repo row of "where" (enter: the repo picker).
    Repo,
    /// The space row below the repo (a repo in 0 space while spaces exist): ←→ pick.
    Space,
    /// The issue row of "where" (a repo with a tracker).
    Issue,
    /// The access row of "where" (enter: the sandbox access panel).
    Access,
    /// The devices of the sidebar (a wide screen): where the thread runs.
    Devices,
    /// The branch row of "where" (enter: the where dropdown).
    Where,
    /// Checkboxes below the where row: checkout, stash.
    Opts,
    Agents,
    Notes,
    Prompt,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Act {
    Filter,
    ThreadFilter,
    /// An action of the thread list (archive, unarchive, edit).
    Thread(crate::features::thread_list::Act),
    AgentFilter,
    DeleteNote,
    EditNote,
    CopyPaths,
    ClearSelection,
    CollapseAll,
    ExpandAll,
    Reload,
    AddAlias,
    DeleteThreads,
    NewAgent,
    EditAgent,
    DeleteAgent,
    Start,
    EditPrompt,
    OpenNotes,
    SaveDraft,
    Reset,
    /// The threads popup opened / closed.
    Threads,
    /// The keys out of the code tab's editor.
    HandOff,
    /// The keys into it.
    Editor,
    Notifications,
    Quit,
}

/// A row of the start screen's context menu: a command of the screen, the sequence of the agents
/// card under the cursor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum StartCtx {
    Run(Act),
    Sequence,
    /// The open PR's own menu.
    Request(crate::ui::context_menu::Act),
}

#[derive(Clone, Copy)]
pub(super) struct Cmd {
    pub(super) key: &'static str,
    pub(super) label: &'static str,
    pub(super) act: Act,
}

pub(super) enum ConfirmAction {
    Note(String),
    Threads(Vec<Worktree>),
    Agent(Box<Agent>),
    /// Esc on an agent form with edits: yes drops them, no: back to the form.
    DiscardAgent(Box<AgentForm>),
    /// The menu command "reset" of the task: where row, notes, context back to the start.
    ResetTask,
}

pub(super) enum Modal {
    Confirm {
        title: String,
        question: String,
        yes: bool,
        action: ConfirmAction,
    },
    Info {
        title: String,
        lines: Vec<Line<'static>>,
        scroll: u16,
    },
    Agent(Box<AgentForm>),
}

#[derive(Default)]
pub(super) struct Regions {
    pub(super) tabs: Vec<(Rect, Tab)>,
    /// The notifications in the header.
    pub(super) badge: Rect,
    /// The drafts row's files button (the task's attachments); the open files tab's area.
    pub(super) files_button: Rect,
    pub(super) attachments_area: Rect,
    pub(super) list: Rect,
    pub(super) preview: Rect,
    pub(super) menu_rows: Vec<(Rect, usize)>,
    pub(super) buttons: Vec<(Rect, bool)>,
    pub(super) notes_label: Rect,
    pub(super) where_row: Rect,
    /// The repo row, its chip (anchor of the repo picker), the open picker's area.
    pub(super) repo_row: Rect,
    pub(super) repo_chip: Rect,
    pub(super) issue_row: Rect,
    pub(super) access_row: Rect,
    /// The start row's buttons: start (ctrl+enter), more options (the first-run form).
    pub(super) start_button: Rect,
    pub(super) more_button: Rect,
    pub(super) repo_pick: Rect,
    /// The open sequence dropdown: its area, rows (area, 0 = 0 sequence / I = sequence); the steps dropdown:
    /// its rows (area, step).
    pub(super) sequence_menu: Rect,
    pub(super) sequence_rows: Vec<(Rect, usize)>,
    pub(super) sequence_steps: Vec<(Rect, usize)>,
    /// The where chip (anchor of the where dropdown), the rows of the open dropdown (area, choice).
    pub(super) where_chip: Rect,
    pub(super) where_rows: Vec<(Rect, usize)>,
    /// The issue chip (anchor of the issue picker), the rows of the open picker (area, issue index).
    pub(super) issue_chip: Rect,
    pub(super) issue_rows: Vec<(Rect, usize)>,
    /// Rows of the open harness / model dropdown of the agent form (area, row).
    pub(super) form_rows: Vec<(Rect, usize)>,
    pub(super) task_agents: Rect,
    /// Checkboxes of the opts row: (area, 0 checkout / 1 stash).
    pub(super) opts: Vec<(Rect, usize)>,
    /// "view drafts (n)" field, and the rows of its open dropdown (area, draft).
    pub(super) drafts: Rect,
    /// "save as draft" button, right of "view drafts (n)".
    pub(super) save_draft: Rect,
    pub(super) draft_rows: Vec<(Rect, usize)>,
    /// The open drafts dropdown (a click in it: 0 close).
    pub(super) drafts_menu: Rect,
}

/// The result of a 1-off action that ran off the UI thread.
pub(super) enum Job {
    /// Threads deleted: the report.
    Threads(Vec<Line<'static>>),
    /// An agent deleted: the report.
    AgentDeleted(Vec<Line<'static>>),
    /// An agent saved: its live sessions restarted (the toast's text).
    Restarted(String),
}
