//! The thread list of the thread sidebar (a quick switch) and the start
//! screen's (manage: preview, 1 more click to open). Letters filter in both. 1 look: thread cards, the repo
//! tabs, the view tabs (active · archived; the start screen also: worktrees
//! without thread, claude sessions: their rows are the host's), the status tabs (open · stale ·
//! shipped · all: a fixed row above the list, out of its scroll), a name filter.
//!
//! Actions on the card under the cursor (the start screen: or the selection): open, archive /
//! unarchive, mark open / mark shipped / unmark (the owner's status where the derived one is
//! wrong), edit, delete. ctrl+.: their dropdown, where a letter runs its action.
//! Archive and delete ask first (1 row). Edit: a form (title, repo, linked repos, agents). The
//! jobs run off the UI thread; their result shows on the list's last row.

use crate::ui::dissolve::Dissolve;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};

use crate::ui::tab_group::TabGroup;
use crate::ui::textarea::TextArea;
use crate::ui::theme;
use crate::ui::thread_card::{self, Card};

/// Menu (quick switch) or start screen (manage).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mode {
    Switch,
    Manage,
}

/// The view tabs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum View {
    Active,
    Archived,
    /// Start screen: worktrees without a thread (the host's rows).
    Worktrees,
    /// Start screen: Claude Code sessions (the host's rows).
    Claude,
}

impl View {
    fn label(self) -> &'static str {
        match self {
            View::Active => "active",
            View::Archived => "archived",
            View::Worktrees => "worktrees",
            View::Claude => "claude",
        }
    }

    /// Thread cards (else the host's rows).
    pub(crate) fn cards(self) -> bool {
        matches!(self, View::Active | View::Archived)
    }
}

/// The list has the host's keys, or not.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Keys {
    Held,
    Away,
}

/// Where the keys go: the repo tabs, the view tabs, the space row, the status tabs, the list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Focus {
    Repos,
    Views,
    Space,
    Status,
    List,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Act {
    Open,
    Archive,
    Unarchive,
    /// The owner's status by hand (`store::Mark`), where the derived one is wrong.
    MarkOpen,
    MarkShipped,
    Unmark,
    Edit,
    /// Manage: its last response in / out of the new task's context: the host's.
    Context,
    Delete,
}

impl Act {
    fn label(self) -> &'static str {
        match self {
            Act::Open => "open",
            Act::Archive => "archive: worktree + branch go",
            Act::Unarchive => "unarchive",
            Act::MarkOpen => "mark open: stays open, 0 auto-archive",
            Act::MarkShipped => "mark shipped: until its agents work again",
            Act::Unmark => "unmark: status from git and the agents again",
            Act::Context => "context: its last response in / out",
            Act::Edit => "edit: title, repo, linked repos, agents",
            Act::Delete => "delete: thread + worktree",
        }
    }
}

/// What the host does after a key / click.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Out {
    /// Done here.
    None,
    /// Not a key of the list: the host's.
    Pass,
    /// ↑ above the repo tabs: the host's tab bar.
    Up,
    Open(Box<Card>),
    /// `Act::Context` on the card under the cursor.
    Context,
    /// The thread in view got archived / deleted: the host goes to the start screen.
    Home,
}

/// A repo tab.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum RepoTab {
    Repo(PathBuf),
    Outside,
    All,
}

impl RepoTab {
    pub(crate) fn keeps(&self, repo: Option<&Path>) -> bool {
        match self {
            RepoTab::Repo(path) => repo == Some(path.as_path()),
            RepoTab::Outside => repo.is_none(),
            RepoTab::All => true,
        }
    }

    fn label(&self) -> String {
        match self {
            RepoTab::Repo(path) => repo_name(path),
            RepoTab::Outside => "outside git".into(),
            RepoTab::All => "all".into(),
        }
    }
}

/// A status tab of the active view: the cards of 1 section, or all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StatusTab {
    Open,
    Stale,
    Shipped,
    All,
}

impl StatusTab {
    const ALL: [StatusTab; 4] = [StatusTab::Open, StatusTab::Stale, StatusTab::Shipped, StatusTab::All];

    /// The tab of section S (`ThreadList::section`).
    fn of(section: u8) -> StatusTab {
        match section {
            0 => StatusTab::Open,
            1 => StatusTab::Stale,
            _ => StatusTab::Shipped,
        }
    }

    pub(crate) fn keeps(self, section: u8) -> bool {
        self == StatusTab::All || self == StatusTab::of(section)
    }

    fn label(self) -> &'static str {
        match self {
            StatusTab::Open => "open",
            StatusTab::Stale => "stale",
            StatusTab::Shipped => "shipped",
            StatusTab::All => "all",
        }
    }

    /// Muted text right of the tabs, while the tab is picked.
    fn hint(self) -> &'static str {
        match self {
            StatusTab::Stale => "0 code or on main, idle 3+ days: go on or archive",
            StatusTab::Shipped => "archive?",
            _ => "",
        }
    }
}

fn repo_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Archive / delete wait for a yes. HELD: threads an archive held (`NotArchived::Held`), their
/// risks: the 2nd question, its yes archives them anyway.
struct Pending {
    act: Act,
    ids: Vec<String>,
    held: Vec<(String, Vec<String>)>,
}

/// A job's end: its status text, an error, the threads it held (`Pending::held`).
struct JobEnd {
    text: String,
    err: bool,
    held: Vec<(String, Vec<String>)>,
}

impl From<(String, bool)> for JobEnd {
    fn from((text, err): (String, bool)) -> Self {
        Self {
            text,
            err,
            held: Vec::new(),
        }
    }
}

/// A job's result shows this long.
const STATUS_FOR: Duration = Duration::from_secs(8);

/// Thread cards, read in the background (also saved: the next list shows them at once).
fn read_cards() -> Receiver<Vec<Card>> {
    let (tx, rx) = crate::infra::bus::channel();

    std::thread::spawn(move || {
        let cards = thread_card::load();

        crate::infra::background::save("cards", &cards);
        let _ = tx.send(cards);

        crate::infra::bus::wake();
    });

    rx
}

pub(crate) struct ThreadList {
    pub mode: Mode,
    /// Where the cards' text starts.
    pub cards_at: CardsAt,
    pub cards: Vec<Card>,
    /// The spaces: the row `space` (1+), the cards' marks (tests: the ones the test sets).
    pub spaces: Vec<crate::domain::spaces::Space>,
    /// The thread in view (the menu over a thread): its repo tab first, `here` on its card.
    here: Option<String>,
    /// The repo of the start screen (its tab first; None: `all` first).
    home_repo: Option<PathBuf>,
    pub filter: TextArea,
    pub cursor: usize,
    /// 1st virtual row in view.
    offset: u16,
    /// The picked threads (space).
    pub sel: HashSet<String>,
    /// Chains (root ids) shown with all their threads (→).
    unfolded: HashSet<String>,
    repos: TabGroup,
    repo_pick: Option<RepoTab>,
    views: TabGroup,
    pub view: View,
    stats: TabGroup,
    /// The picked status tab (None: the section of the thread in view, else open).
    pub stat_pick: Option<StatusTab>,
    pub focus: Focus,
    /// Manage: rows of the host's views (worktrees, claude): the counts on the view tabs, their
    /// repos in the repo tabs.
    pub extra: [(usize, Vec<Option<PathBuf>>); 2],
    /// Jobs run on their own thread (tests: at once, the perf case: on their thread).
    pub inline: bool,
    /// Away: the host gave the keys elsewhere (sidebar): 0 cursor, the thread in view keeps its
    /// highlight.
    pub keys: Keys,
    form: Option<Form>,
    /// Agent names (the edit form's agents).
    pub roster: Vec<String>,
    pub list: Rect,
    card_reads: CardReads,
    job_state: JobState,
    hit_regions: HitRegions,
}

impl ThreadList {
    /// CARDS: the host's (empty: the last read at once, a new read in the background).
    pub(crate) fn new(mode: Mode, here: Option<String>, home_repo: Option<PathBuf>, cards: Vec<Card>) -> ThreadList {
        // tests: 0 reads of the machine's threads, the cards the test gave
        let machine = !cfg!(test);
        let read = cards.is_empty() && machine;
        let loading = read.then(read_cards);

        let cards = if read {
            crate::infra::background::snapshot("cards").unwrap_or_default()
        } else {
            cards
        };

        let mut filter = TextArea::new(true, "type to filter");

        filter.style = Some(theme::text());

        Self {
            mode,
            cards_at: CardsAt::Indented,
            cards,
            spaces: if machine {
                crate::domain::spaces::all()
            } else {
                Vec::new()
            },
            here,
            home_repo,
            filter,
            cursor: 0,
            offset: 0,
            sel: HashSet::new(),
            unfolded: HashSet::new(),
            repos: TabGroup::default(),
            repo_pick: None,
            views: TabGroup::default(),
            view: View::Active,
            stats: TabGroup::default(),
            stat_pick: None,
            focus: Focus::List,
            extra: Default::default(),
            inline: !machine,
            keys: Keys::Held,
            form: None,
            roster: Vec::new(),
            list: Rect::default(),
            card_reads: new_card_reads(loading, machine),
            job_state: JobState::default(),
            hit_regions: HitRegions::default(),
        }
    }

    /// A new read now (a job ended, the host's `r`).
    pub(crate) fn reload(&mut self) {
        if self.card_reads.machine && self.card_reads.loading.is_none() {
            self.card_reads.loading = Some(read_cards());
            self.card_reads.cards_at = Some(Instant::now());
        }
    }

    /// A background read on its way, a job, a status that times out: the host draws often.
    pub(crate) fn waiting(&self) -> bool {
        self.card_reads.loading.is_some() || self.job_state.job.is_some() || self.job_state.status.is_some()
    }

    /// A job ended since the last call: the host reads its rows again.
    pub(crate) fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.job_state.changed)
    }

    /// A thread's edit form is open.
    pub(crate) fn editing(&self) -> bool {
        self.form.is_some()
    }

    /// The list takes esc / enter itself (a form, a question, the dropdown).
    pub(crate) fn modal(&self) -> bool {
        self.form.is_some() || self.job_state.pending.is_some() || self.job_state.actions.is_some()
    }

    /// TEXT into the open form's title, else the filter (true). A question, the dropdown: 0 text.
    pub(crate) fn paste(&mut self, text: &str) -> bool {
        if let Some(form) = self.form.as_mut().filter(|form| form.row == 0) {
            form.title.insert(text);
            return false;
        }

        if self.modal() {
            return false;
        }

        self.filter.insert(text);
        self.cursor = 0;

        true
    }

    /// esc has work here (a typed filter, picks): the keys stay.
    pub(crate) fn holds_esc(&self) -> bool {
        self.modal() || !self.sel.is_empty() || !self.filter.text().is_empty()
    }

    fn done(&mut self, text: String, err: bool) {
        self.job_state.status = Some((text, err, Instant::now()));
        self.job_state.changed = true;

        // a read from before the end: dropped, a new one ends the moved cards
        self.card_reads.loading = None;
        self.job_state.settle = true;
        self.reload();
    }

    /// New cards (a read): the cursor stays on its thread. Moved cards (a job on its way) as
    /// the job leaves them.
    pub(crate) fn set_cards(&mut self, cards: Vec<Card>) {
        set_cards_thread_list(self, cards);
    }

    pub(crate) fn query(&self) -> String {
        self.filter.text()
    }
}

// ---------- edit form ----------

#[cfg(test)]
#[path = "thread_list_tests.rs"]
mod tests;

mod draw;
mod draw_helpers;
mod key;
mod key_helpers;
mod mouse;
mod poll;

mod tabs;

mod chains;

mod selection;

mod groups;

mod lines;
mod waiting;
pub(crate) use waiting::{NONE_WAITS, visited};

mod space_row;

mod actions;

mod hints;

mod form;
mod form_draw;
use form::{Form, FormOut};

fn apply_moved(cards: &mut Vec<Card>, thread_list: &mut ThreadList) {
    cards.retain(|card| !matches!(thread_list.job_state.moved.get(&card.id), Some(None)));

    for card in cards {
        if let Some(Some(state)) = thread_list.job_state.moved.get(&card.id) {
            card.state = state.clone();
        }
    }
}

struct CardReads {
    /// Reads the machine's threads (tests: only the cards they gave).
    machine: bool,
    loading: Option<Receiver<Vec<Card>>>,
    cards_at: Option<Instant>,
    /// `landed::version` of the cards' lands.
    land_v: u64,
    /// Bus topics: a thread changed → the cards again.
    topics: crate::infra::bus::Topics,
    cards_due: bool,
    /// Data version of the cards (a new read dissolves in).
    version: u64,
    fx: crate::ui::dissolve::Dissolve,
}
/// Where the cards' text starts.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CardsAt {
    /// 2 columns right of the filter labels, 1 empty row above the 1st card.
    Indented,
    /// In the column of the filter labels, 0 empty row above the 1st card (the chat view's
    /// sidebar): the card rows reach 1 column left of the list.
    Flush,
    /// 1 row per card, 0 tab rows (the box over a small window).
    Lines,
}

#[derive(Default)]
struct JobState {
    /// The actions dropdown: its cursor.
    actions: Option<usize>,
    pending: Option<Pending>,
    job: Option<Receiver<JobEnd>>,
    /// Cards a job acts on, as the job leaves them (Some: their new state; None: gone): shown at
    /// once, over every read until the 1st read after the job's end.
    moved: HashMap<String, Option<String>>,
    /// A job ended: the next read clears `moved`.
    settle: bool,
    status: Option<(String, bool, Instant)>,
    /// A job ended: the host reads its own rows again (`take_changed`).
    changed: bool,
}
#[derive(Default)]
struct HitRegions {
    /// Last draw: card rows, dropdown rows, the list.
    rows: Vec<(Rect, usize)>,
    act_rows: Vec<(Rect, Act)>,
    spaces: crate::ui::space_filter::Pills,
}

fn set_cards_thread_list(state: &mut ThreadList, mut cards: Vec<Card>) {
    // the thread on screen is read as it comes, its seen mark follows later
    if let Some(card) = cards.iter_mut().find(|card| Some(&card.id) == state.here.as_ref()) {
        card.unread = false;
    }

    if !state.job_state.moved.is_empty() {
        apply_moved(&mut cards, state);
    }

    if cards == state.cards {
        return;
    }

    let picked = state.current().map(|card| card.id.clone());

    state.cards = cards;
    state.card_reads.version += 1;
    let ids: HashSet<&str> = state.cards.iter().map(|card| card.id.as_str()).collect();

    state.sel.retain(|id| ids.contains(id.as_str()));

    if let Some(id) = picked
        && let Some(row) = state.visible().iter().position(|&i| state.cards[i].id == id)
    {
        state.cursor = row;
    }
}

fn new_card_reads(loading: Option<Receiver<Vec<Card>>>, machine: bool) -> CardReads {
    CardReads {
        machine,
        cards_at: loading.is_some().then(Instant::now),
        land_v: crate::domain::landed::version(),
        topics: crate::infra::bus::subscribe(),
        cards_due: false,
        loading,
        version: 0,
        fx: Dissolve::default(),
    }
}
