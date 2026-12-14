//! `>` in a prompt input: a command dropdown above the prompt box (never over it), filtered as the
//! text after the `>` is typed. The 1st level in sections (`context`, `thread`, `agents`, `task`),
//! each under a rule with its label; a label is never a row, a section with 0 rows (this screen,
//! this filter) shows 0 label. Levels, each a dropdown beside its parent (0 room beside: above them):
//! - `mention` → kinds (files, notes, threads, artifacts, branches) → the items of the kind: oldest
//!   on top, the latest at the bottom and current; typed text: fuzzy matches, the best at the
//!   bottom. enter / tab inserts the item, quoted after its kind: `branch "perf/test"`. `threads`:
//!   a repo menu first (`all repos` on top, the latest repo below, this repo at the bottom and
//!   current; 1 repo: 0 menu), the id after the title: `thread "x" (id 6af1…)`.
//! - `branch` (thread view): the thread copied into a new one, the view switches to it.
//! - `skills` → the skills of the thread's harnesses, with their description; enter inserts `/name`.
//! - `sandbox` (thread view) → the thread's agents + `all agents`: out of the sandbox, or back in.
//!
//! ↑↓ move (items: the item goes into the text at once, a live preview), enter / tab open the next level. esc (or ← / ⌫ on an empty filter): 1 level back; on
//! the 1st level: closed until the next `>`.

use std::collections::{HashMap, HashSet};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::ui::dropdown;
use crate::ui::textarea::{Pos, TextArea};
use crate::ui::theme;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Kind {
    Files,
    Notes,
    Threads,
    Artifacts,
    Branches,
    Skills,
    /// The open GitHub issues of the repo (`gh issue list`).
    Issues,
}

/// A command the host runs (it has the thread).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Action {
    Branch,
    Handoff,
    Reload,
    /// The flow box of the agent a message goes to now, on the flows (change / set its flow).
    Flow,
    /// The token report of the thread into its log.
    Tokens,
    /// The agents' contexts compacted (the harness's own compaction, else a fresh session with a
    /// summary).
    Compact,
    /// The files back as before the agents' last turn that changed them (`engine::undo`).
    Undo,
    /// The issue picker of the repo's tracker (task screen).
    Issue,
    /// `sandbox` → a row: its agent (an index into `Command::agents`; None: all agents) leaves
    /// the thread's sandbox, or goes back in.
    Sandbox(Option<usize>),
}

/// A dropdown of the open path.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Level {
    Commands,
    /// Kinds of `mention`.
    Kinds,
    /// The repos of `threads` (`repos.rs`), before their threads.
    Repos,
    Items(Kind),
    /// The agents of `sandbox`.
    Sandbox,
}

const MENTION: usize = 0;
const SKILLS: usize = 1;
const BRANCH: usize = 2;
const HANDOFF: usize = 3;
const SUB: usize = 4;
const SPLIT: usize = 5;
const FLOW: usize = 6;
const RELOAD: usize = 7;
const COMPACT: usize = 8;
const TOKENS: usize = 9;
const UNDO: usize = 10;
const SANDBOX: usize = 11;
const ISSUE: usize = 12;
/// Commands that run at once (the `>text` goes): only in a thread.
const ACTIONS: [usize; 7] = [BRANCH, HANDOFF, RELOAD, FLOW, TOKENS, COMPACT, UNDO];
/// Commands that run at once: only on the task screen (0 thread).
const STARTS: [usize; 1] = [ISSUE];
/// Commands whose text stays: a task follows (`>sub task`, `>split task`).
const TASKS: [usize; 2] = [SUB, SPLIT];
/// Labels of the 1st level's sections, in their order.
const SECTIONS: [&str; 4] = ["context", "thread", "agents", "task"];
/// 1st level, in section order: name, what it does, its section (index into SECTIONS).
const COMMANDS: [(&str, &str, usize); 13] = [
    ("mention", "path · name · url", 0),
    ("skills", "of the harnesses", 0),
    ("branch", "copy of this thread", 1),
    ("handoff", "new thread from a summary of this one", 1),
    ("sub", "sub-thread: 0 history, same checkout, reports here", 1),
    ("split", "read-only workers explore, the agent writes", 1),
    ("flow", "set / change the flow of the agent a message goes to", 2),
    ("reload", "new harness sessions: MCP servers, settings", 2),
    ("compact", "shrink the agents' contexts, the thread stays", 2),
    ("tokens", "where this thread's tokens go", 2),
    ("undo", "files back as before the agents' last turn", 2),
    ("sandbox", "exit the sandbox: per agent, this thread", 2),
    ("issue", "task from an issue", 3),
];
/// 2nd level of `mention`: kind, name, what goes into the text.
const KINDS: [(Kind, &str, &str); 6] = [
    (Kind::Files, "files", "relative path"),
    (Kind::Notes, "notes", "path"),
    (Kind::Threads, "threads", "name"),
    (Kind::Artifacts, "artifacts", "url"),
    (Kind::Branches, "branches", "name"),
    (Kind::Issues, "issues", "#number title"),
];

/// Widest item dropdown (columns); skills (name + description): wider.
const MAX_W: usize = 72;
const MAX_W_SKILLS: usize = 110;
/// Most rows of the description box above the skills.
const INFO_ROWS: usize = 6;
/// Most files listed (the newest win).
const MAX_FILES: usize = 50_000;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Item {
    /// Shown, and what the typed text matches.
    pub label: String,
    /// Shown right, gray (age, place, description), cut to the room.
    pub detail: String,
    /// Goes into the text.
    pub insert: String,
    /// Seconds since the epoch (skills: the row number): the order.
    pub time: u64,
    /// Long text of the current row, in a box above the dropdown (skills: the description).
    pub info: String,
    /// Threads: the main checkout of the thread's repo (empty: outside git), for the repo menu.
    pub group: String,
    /// Threads: the thread id, after the title in the text (`thread_read` reads any repo's thread).
    pub id: String,
}

#[derive(Default)]
pub(crate) struct Command {
    /// The `>` this state belongs to. Another `>`: 1st level again.
    at: Option<Pos>,
    /// esc on the 1st level of the `>` at this position: closed until another `>`.
    closed: Option<Pos>,
    /// Open levels below the commands (`Kinds`, `Items`).
    path: Vec<Level>,
    /// Per level: the row (menus: its index in COMMANDS / KINDS once a submenu is open), the 1st row in view.
    cursor: [usize; 4],
    offset: [usize; 4],
    /// The repo row picked in `Repos`: the threads it keeps. None: every item.
    repo: Option<RepoPick>,
    /// Main checkout of `cwd`'s repo: the last row of `Repos`.
    here_repo: Option<String>,
    /// Typed text the cursor of the open level belongs to (new text: the cursor goes to its default).
    seen: Option<(usize, String)>,
    items: Vec<Item>,
    /// Items in view order for the filter text (index into `items`).
    matched: (String, Vec<usize>),
    /// Widest label + detail of the items.
    items_w: usize,
    /// The artifact scan runs: the items come later.
    loading: bool,
    reads: crate::infra::background::Reads<String, Vec<Item>>,
    cache: HashMap<String, Vec<Item>>,
    source: Option<String>,
    title_reads: crate::infra::background::Reads<String, Option<String>>,
    title_checked: HashSet<String>,
    /// ↑↓ on items: the item in the text in place of `>query` (the typed query: the filter).
    preview: dropdown::Preview,
    /// Rows of the last draw (mouse): area, level, row.
    rows: Vec<(Rect, usize, usize)>,
    /// Dropdown areas of the last draw.
    areas: Vec<Rect>,
    /// Files: the repo / worktree (else the dir) they come from.
    pub cwd: PathBuf,
    /// A thread is open: `branch` shows.
    pub can_branch: bool,
    /// Harnesses of the thread's agents (task screen: of the picked agents), for `skills`.
    pub harnesses: Vec<String>,
    /// The thread's space (task screen: of the repo): `threads` lists it and 0-space ones.
    pub space: Option<String>,
    /// The repo has a tracker (`.codehead/tracker.toml`): `issue` shows on the task screen.
    pub issues: bool,
    /// The thread's agents for `sandbox` (thread view): where each runs.
    pub agents: Vec<SandboxRow>,
    /// `branch` picked: the host takes it.
    pub action: Option<Action>,
}

fn secs(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs())
}

fn age(time: u64) -> String {
    if time == 0 {
        String::new()
    } else {
        crate::domain::notes::ago(UNIX_EPOCH + Duration::from_secs(time))
    }
}

/// Fuzzy score of Q in a path-like LABEL, like the VS Code file picker: Q's chars in order, a run
/// and a word start score more, a match in the last path part counts double. None: 0 match.
pub(crate) fn score(query: &str, label: &str) -> Option<i64> {
    let lower = query.to_lowercase();
    let whole = crate::domain::matcher::fuzzy(&lower, label)?;
    let base = label.rsplit('/').next().unwrap_or(label);
    let in_base = crate::domain::matcher::fuzzy(&lower, base).map_or(0, |points| points * 2);

    // a shorter label with the same match: closer to what was typed
    Some(whole.max(in_base) * 4 - (label.chars().count() as i64).min(200) / 8)
}

/// Items in view order for Q: all by time (oldest first, the latest last); with text: the matches,
/// the best last (ties: the newer last). A match in the long text (`info`) only: before the others.
pub(crate) fn matches(items: &[Item], query: &str) -> Vec<usize> {
    if query.is_empty() {
        return (0..items.len()).collect();
    }

    let in_info = |item: &Item| {
        if item.info.is_empty() {
            None
        } else {
            crate::domain::matcher::fuzzy(&query.to_lowercase(), &item.info)
                .filter(|points| *points >= 100)
                .map(|points| points - 10_000)
        }
    };

    let mut scored: Vec<(i64, usize)> = items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| {
            score(query, &item.label)
                .or_else(|| in_info(item))
                .map(|points| (points, i))
        })
        .collect();

    scored.sort_by_key(|(points, i)| (*points, items[*i].time, *i));
    scored.into_iter().map(|(_, i)| i).collect()
}

/// The last W columns of S (`…` in front when cut): a path keeps its file name.
fn tail(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_string();
    }

    let mut out: Vec<char> = Vec::new();
    let mut used = 1;

    for character in text.chars().rev() {
        let char_width = character.width().unwrap_or(0);
        if used + char_width > width {
            break;
        }

        used += char_width;
        out.push(character);
    }

    out.push('…');

    out.iter().rev().collect()
}

/// The first W columns of S (`…` at the end when cut).
fn head(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_string();
    }

    let mut out = String::new();
    let mut used = 1;

    for character in text.chars() {
        let char_width = character.width().unwrap_or(0);
        if used + char_width > width {
            break;
        }

        used += char_width;
        out.push(character);
    }

    out.push('…');

    out
}

impl Command {
    pub(crate) fn new(cwd: &Path) -> Command {
        Command {
            cwd: cwd.to_path_buf(),
            ..Default::default()
        }
    }

    /// The `>` under the cursor + the text after it. None: closed (state back to the 1st level).
    fn sync(&mut self, input: &TextArea) -> Option<(Pos, String)> {
        sync_command(self, input)
    }

    /// The artifact scan runs: draw again soon.
    pub(crate) fn busy(&self) -> bool {
        self.loading || self.reads.pending() > 0 || self.title_reads.pending() > 0
    }

    fn load(&mut self, kind: Kind) {
        load_command(self, kind);
    }

    /// Skills read top-down (a → z, the 1st row current); the other lists: the latest at the bottom, current.
    fn from_top(level: Level) -> bool {
        !matches!(level, Level::Repos) && !matches!(level, Level::Items(kind) if kind != Kind::Skills)
    }

    /// Rows of the open level for Q, the cursor on its default after new text.
    fn settle(&mut self, query: &str) -> usize {
        settle_command(self, query)
    }

    /// Dropdown areas of the last draw.
    #[cfg(test)]
    pub(crate) fn areas(&self) -> &[Rect] {
        &self.areas
    }

    /// The dropdown shows (as `key` sees it: a deeper level, or 1+ command matching the text).
    pub(crate) fn is_open(&mut self, input: &TextArea) -> bool {
        let Some((_, query)) = self.sync(input) else {
            return false;
        };

        self.settle(&query) > 0 || self::depth(self) > 0
    }

    /// Row of the last draw at P (hover).
    pub(crate) fn row_at(&self, at: Position) -> Option<Rect> {
        self.rows
            .iter()
            .map(|(rect, _, _)| *rect)
            .find(|rect| rect.contains(at))
    }
}

#[cfg(test)]
#[path = "prompt_input_command_tests.rs"]
mod tests;

mod key;
mod mouse;
mod placement;
mod render;
mod updates;

#[cfg(test)]
fn set_test_items(kind: Kind, items: Vec<Item>, command: &mut Command) {
    command.path = if kind == Kind::Skills {
        vec![Level::Items(kind)]
    } else {
        vec![Level::Kinds, Level::Items(kind)]
    };

    command.items = items;
    self::set_items(command);
}

#[cfg(test)]
fn open_level(input: &TextArea, command: &mut Command) -> Option<usize> {
    command.sync(input).map(|_| self::depth(command))
}

/// The `>` of INPUT on `mention` → `threads` → the repo menu of THREADS (read), this repo HERE.
#[cfg(test)]
pub(crate) fn open_test_repos(input: &TextArea, command: &mut Command, threads: Vec<Item>, here: &str) {
    command.sync(input);
    command.here_repo = Some(here.into());
    command.path = vec![Level::Kinds, Level::Repos];
    command.items = threads;
    self::set_items(command);
}

mod sources;
use sources::{CacheScope, branches, issues, threads};
pub(crate) use sources::{files, notes, skills};

mod artifacts;
pub(crate) use artifacts::scan_artifacts;
#[cfg(test)]
use artifacts::{page_title, transcript_titles};
use artifacts::{request_artifact_titles, update_artifact_labels, update_cached_titles};

fn apply_current_source(source: &str, items: Vec<Item>, command: &mut Command) {
    if command.source.as_deref() == Some(source) {
        command.loading = false;
        command.update_items(items);
    }
}

fn sync_command(command: &mut Command, input: &TextArea) -> Option<(Pos, String)> {
    // a live preview in the text: the `>query` typed before it stays open
    if let Some((at, typed)) = command.preview.typed(input)
        && command.at == Some(at)
    {
        return Some((at, typed.chars().skip(1).collect()));
    }

    let found = input.command();

    // the cursor left the closed `>`: a `>` typed there later opens again
    if found.is_none() {
        command.closed = None;
    }

    let Some((at, query)) = found.filter(|(at, _)| command.closed != Some(*at)) else {
        self::reset(command);
        return None;
    };

    if command.at != Some(at) {
        self::reset(command);
        command.at = Some(at);
    }

    Some((at, query))
}

fn load_command(command: &mut Command, kind: Kind) {
    let cwd = command.cwd.clone();
    let harnesses = command.harnesses.clone();
    let space = command.space.clone();
    let root = crate::infra::config::notes();
    let scope = CacheScope {
        kind,
        cwd: &cwd,
        root: &root,
        harnesses: &harnesses,
        space: space.as_deref(),
    }
    .to_string();
    let name = format!("mention-{}", crate::infra::background::scope(Path::new(&scope)));
    let cached = command
        .cache
        .entry(scope.clone())
        .or_insert_with(|| crate::infra::background::snapshot(&name).unwrap_or_default());

    command.items = cached.clone();
    command.loading = command.items.is_empty();

    if kind == Kind::Threads {
        command.here_repo = crate::domain::threads::repo_root(&cwd).map(|repo| repo.display().to_string());
    }

    command.source = Some(scope.clone());

    command.reads.request(scope, move || {
        let items = match kind {
            Kind::Files => files(&cwd),
            Kind::Notes => notes(&root),
            Kind::Threads => threads(space.as_deref()),
            Kind::Branches => branches(&cwd),
            Kind::Issues => issues(&cwd),
            Kind::Skills => skills(&harnesses, &cwd),
            Kind::Artifacts => scan_artifacts(&crate::infra::config::home().join(".claude/projects")),
        };

        crate::infra::background::save(&name, &items);
        items
    });

    self::set_items(command);
}

fn settle_command(command: &mut Command, query: &str) -> usize {
    for (source, items) in command.reads.poll() {
        command.cache.insert(source.clone(), items.clone());

        apply_current_source(&source, items, command);
    }

    for (url, title) in command.title_reads.poll() {
        if let Some(title) = title {
            update_cached_titles(command, &url, &title);

            let mut items = command.items.clone();

            update_artifact_labels(&url, &mut items, &title);

            command.update_items(items);
        }
    }

    if self::level(self::depth(command), command) == Level::Items(Kind::Artifacts) {
        request_artifact_titles(command);
    }

    repos::skip_single(command);

    let depth = self::depth(command);
    let level = self::level(depth, command);

    let count = if let Level::Items(_) = level {
        update_matches(command, query, level);

        command.matched.1.len()
    } else {
        self::menu(level, query, command).len()
    };

    if command
        .seen
        .as_ref()
        .is_none_or(|(seen_depth, seen_query)| *seen_depth != depth || seen_query != query)
    {
        let top = Command::from_top(level);

        // a menu in sections: the best match current, wherever its section sits
        let start = if matches!(level, Level::Items(_)) {
            0
        } else {
            self::best(level, query, command)
        };

        command.cursor[depth] = if top { start } else { count.saturating_sub(1) };

        command.offset[depth] = if top {
            0
        } else {
            count.saturating_sub(dropdown::MAX_ROWS)
        };

        command.seen = Some((depth, query.to_string()));
    }

    command.cursor[depth] = command.cursor[depth].min(count.saturating_sub(1));

    count
}

fn update_matches(command: &mut Command, query: &str, level: Level) {
    if command.matched.0 != query {
        let mut order = repos::visible(command, query);

        // top-down list: the best match on top
        if Command::from_top(level) && !query.is_empty() {
            order.reverse();
        }

        command.matched = (query.to_string(), order);
    }
}

mod mention;
use mention::item_text;
#[cfg(test)]
use mention::mention_text;

mod navigation;
use navigation::{activate, back, best, depth, level, menu, reset, set_items};

mod sandbox;
pub(crate) use sandbox::{SandboxRow, SandboxState};

mod repos;
use repos::RepoPick;
