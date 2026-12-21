//! What an agent learns of edits in its worktree that it did not make: the owner's (in the IDE,
//! between turns) and other agents' (their turns). Before a new turn of an agent, the host puts
//! a note in front of its message: files, new-side line ranges, the owner's diff.
//!
//! Records: git trees of the worktree (tracked + untracked, ignored files left out), written
//! through a temp index: 0 change to the real index, HEAD or a branch. State per thread in
//! `<thread dir>/edits.json`: the tree at each running turn's start, the tree when the last
//! agent at work stopped (`quiet`), each agent's last turn end, the changes since.
//!
//! - owner edits: from `quiet` to the next turn's start (0 agents at work in between). Edits of
//!   the owner while an agent works count as that agent's.
//! - agent edits: from its turn's start to its end.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{now_ms, store, write_atomic};

mod diff_files;
mod steps;
use diff_files::{File, files};
pub(crate) use steps::{Content, Kept, Steps};

/// What an agent gets told (setting `edits`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    Off,
    /// Files and line ranges.
    Files,
    /// Files, line ranges and the owner's diff (max. `MAX_DIFF_LINES`).
    #[default]
    Diff,
}

impl Mode {
    pub(crate) fn parse(text: &str) -> Option<Mode> {
        match text.trim() {
            "off" => Some(Mode::Off),
            "files" => Some(Mode::Files),
            "diff" => Some(Mode::Diff),
            _ => None,
        }
    }
}

/// More untracked files (a build dir not in .gitignore): 0 tree, 0 note.
const MAX_UNTRACKED: usize = 2000;
/// Lines of the owner's diff in a note.
const MAX_DIFF_LINES: usize = 150;
/// Changes kept per thread.
const MAX_LOG: usize = 64;
/// Line ranges per file in a note.
const MAX_RANGES: usize = 4;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct State {
    /// Tree when the last agent at work ended its turn: owner edits start there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    quiet: Option<String>,
    /// Tree at the start of each running turn.
    #[serde(default)]
    start: BTreeMap<String, String>,
    /// End of each agent's last turn, unix ms.
    #[serde(default)]
    seen: BTreeMap<String, u64>,
    #[serde(default)]
    log: Vec<Change>,
    /// The last agent turn that changed files (`undo`): kept when the log drops it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_turn: Option<Change>,
    /// The edits in it, 1 by 1.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    steps: Vec<Kept>,
    /// Files the agents' turns changed, from the repo's top dir → the end of the last such turn
    /// (unix ms): the landed check of a thread on main, the split of a ship. None: 0 turn ended
    /// since codehead keeps this record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    paths: Option<BTreeMap<String, u64>>,
    /// Per agent: the density note of its last turn, for its next message.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    density: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Change {
    ts: u64,
    /// The agent, None: the owner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    by: Option<String>,
    from: String,
    to: String,
}

/// A note for 1 agent: SUMMARY for the thread view (1 line), TEXT for the agent.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Note {
    pub summary: String,
    pub text: String,
}

fn path(id: &str) -> PathBuf {
    store::thread_dir(id).join("edits.json")
}

fn load(id: &str) -> State {
    super::read_record(&path(id))
}

fn save(id: &str, state: &State) {
    if let Ok(bytes) = serde_json::to_vec_pretty(state) {
        let _ = write_atomic(&path(id), &bytes);
    }
}

/// Stdout of `git ARGS` in DIR (INDEX: its index file), None on a failure.
fn git(dir: &Path, args: &[&str], index: Option<&Path>) -> Option<String> {
    crate::infra::git::run(dir, args, index, None).ok()
}

/// Tree of DIR's worktree now (tracked + untracked files, ignored ones left out). None: not
/// in a git worktree, or too many untracked files.
pub(crate) fn tree(dir: &Path) -> Option<String> {
    let (index, _) = git_paths(dir)?;

    write_tree(dir, &index, &[])
}

/// `tree` with its new git objects in STORE: 0 write into the repo.
pub(crate) fn tree_kept(dir: &Path, store: &Path) -> Option<String> {
    let (index, objects) = git_paths(dir)?;

    std::fs::create_dir_all(store).ok()?;

    write_tree(
        dir,
        &index,
        &[
            ("GIT_OBJECT_DIRECTORY", store.as_os_str()),
            ("GIT_ALTERNATE_OBJECT_DIRECTORIES", objects.as_os_str()),
        ],
    )
}

/// The index and the object folder of the repo at DIR.
pub(crate) fn git_paths(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let paths = git(
        dir,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "index",
            "--git-path",
            "objects",
        ],
        None,
    )?;
    let (index, objects) = paths.trim().split_once('\n')?;

    Some((index.into(), objects.into()))
}

fn write_tree(dir: &Path, real: &Path, store: &[(&str, &std::ffi::OsStr)]) -> Option<String> {
    static NEXT_INDEX: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    let untracked = git(dir, &["ls-files", "--others", "--exclude-standard", "-z"], None)?;
    if untracked.matches('\0').count() > MAX_UNTRACKED {
        return None;
    }

    // 1 name per call: 2 calls in 1 ms (threads, tests) never share a temp index
    let sequence = NEXT_INDEX.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = crate::engine::host_temp(&format!("index-{}-{}-{sequence}", std::process::id(), now_ms())).ok()?;

    // a copy of the real index: its stat cache spares hashing unchanged files. With the real
    // index's mtime: git hashes again each entry not older than its index ("racily clean"); a
    // copy dated now would pass a same-size edit in the tick of the last index write as clean
    copy_index(real, &tmp);

    let mut env = store.to_vec();

    env.push(("GIT_INDEX_FILE", tmp.as_os_str()));

    let wait = crate::infra::git::GIT_MAX;
    let run = |args: &[&str]| crate::infra::git::finished(dir, args, &env, None, wait)?.text("git", wait);
    let tree = run(&["add", "-A"]).and_then(|_| run(&["write-tree"])).ok();

    let _ = std::fs::remove_file(&tmp);

    tree.map(|tree| tree.trim().to_string()).filter(|tree| !tree.is_empty())
}

/// The index REAL as TMP, with REAL's mtime.
fn copy_index(real: &Path, tmp: &Path) {
    // the agent writes its git dir: 0 link followed into a hidden file (`copy_out`)
    let (Some(git_dir), Some(name)) = (real.parent(), real.file_name().and_then(|name| name.to_str())) else {
        return;
    };

    let _ = crate::infra::agent_files::copy_out(git_dir, name, tmp);
}

/// A new turn of AGENT starts in DIR (`OTHERS_BUSY`: another agent is mid-turn). Records the
/// turn's start, closes the owner's edits; returns the note for AGENT (0 changes: None).
pub(crate) fn turn_start(id: &str, dir: &Path, agent: &str, others_busy: bool) -> Option<Note> {
    let mode = crate::infra::config::edits();

    // the density check needs the tree at the turn's start too
    if mode == Mode::Off && crate::infra::config::density() == crate::engine::density::Mode::Off {
        return None;
    }

    let now = tree(dir)?;
    let mut state = load(id);

    state.start(now, now_ms(), agent, others_busy);
    let note = state
        .seen
        .get(agent)
        .filter(|_| mode != Mode::Off)
        .and_then(|since| note(dir, &state.log, *since, agent, mode));

    trim(&mut state);
    save(id, &state);

    note
}

/// AGENT's turn ended (`ALL_IDLE`: 0 agents at work now): the density check on its added
/// lines (mode fix: in its files), its edits (STEPS: 1 by 1) go in the log.
pub(crate) fn turn_end(id: &str, dir: &Path, agent: &str, all_idle: bool, steps: Steps) {
    let density = crate::infra::config::density();
    if crate::infra::config::edits() == Mode::Off && density == crate::engine::density::Mode::Off {
        return;
    }

    let Some(mut end) = tree(dir) else { return };
    let mut state = load(id);
    let density_note = state
        .start
        .get(agent)
        .and_then(|start| crate::engine::density::after_turn(dir, start, &end, density));

    if let Some(note) = density_note {
        // mode fix changed files: they count as the agent's own edits
        if density == crate::engine::density::Mode::Fix
            && let Some(fixed) = tree(dir)
        {
            end = fixed;
        }

        state.density.insert(agent.to_string(), note);
    }

    let changed = state
        .start
        .get(agent)
        .map_or_default(|start| changed_paths(dir, start, &end));
    let ended = now_ms();

    if !changed.is_empty() {
        state.steps = steps.keep(dir, &changed);
    }

    state
        .paths
        .get_or_insert_default()
        .extend(changed.into_iter().map(|path| (path, ended)));
    state.end(end, ended, agent, all_idle);
    trim(&mut state);
    save(id, &state);
}

/// The density note of AGENT's last turn, once (`turn_end`).
pub(crate) fn take_density(id: &str, agent: &str) -> Option<String> {
    let mut state = load(id);
    let note = state.density.remove(agent)?;

    save(id, &state);
    Some(note)
}

/// Files the agents of thread ID changed in their turns, from the repo's top dir → the end of
/// the last such turn (unix ms). None: 0 record (edits off, or 0 turn ended since codehead keeps
/// it). A shared checkout: a turn's files include what others changed in its time.
pub(crate) fn own_paths(id: &str) -> Option<BTreeMap<String, u64>> {
    load(id).paths
}

/// Files that differ between trees FROM and TO (git in DIR), from the repo's top dir.
fn changed_paths(dir: &Path, from: &str, to: &str) -> Vec<String> {
    if from == to {
        return Vec::new();
    }

    git(dir, &["diff", "--name-only", "--no-renames", "-z", from, to], None)
        .unwrap_or_default()
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(String::from)
        .collect()
}

/// The last agent turn of a thread that changed files: the trees around it, its edits.
pub(crate) struct LastTurn {
    pub agent: String,
    pub before: String,
    pub after: String,
    pub steps: Vec<Kept>,
}

pub(crate) fn last_agent_change(id: &str) -> Option<LastTurn> {
    let state = load(id);
    let change = state.last_turn?;

    Some(LastTurn {
        agent: change.by?,
        before: change.from,
        after: change.to,
        steps: state.steps,
    })
}

/// The last agent turn of thread ID is undone: never twice.
pub(crate) fn forget_last_turn(id: &str) {
    let mut state = load(id);

    state.last_turn = None;
    state.steps.clear();
    save(id, &state);
}

/// The agent whose turn last changed PATH in DIR (the edits log of thread ID). None: the
/// owner, or 0 record.
pub(crate) fn writer(id: &str, dir: &Path, path: &str) -> Option<String> {
    let state = load(id);

    state
        .log
        .iter()
        .rev()
        .find(|change| {
            git(
                dir,
                &["diff", "--name-only", &change.from, &change.to, "--", path],
                None,
            )
            .is_some_and(|output| !output.trim().is_empty())
        })?
        .by
        .clone()
}

impl State {
    /// A turn of AGENT starts at tree NOW, time TS: the owner's edits since the last agent
    /// stopped (0 agents at work in between) go in the log.
    fn start(&mut self, now: String, ts: u64, agent: &str, others_busy: bool) {
        if !others_busy
            && let Some(quiet) = self.quiet.take()
            && quiet != now
        {
            self.log.push(Change {
                ts,
                by: None,
                from: quiet,
                to: now.clone(),
            });
        }

        self.start.insert(agent.to_string(), now);
    }

    /// AGENT's turn ends at tree END, time TS: its edits go in the log.
    fn end(&mut self, end: String, ts: u64, agent: &str, all_idle: bool) {
        if let Some(start) = self.start.remove(agent)
            && start != end
        {
            let change = Change {
                ts,
                by: Some(agent.to_string()),
                from: start,
                to: end.clone(),
            };

            self.last_turn = Some(change.clone());
            self.log.push(change);
        }

        self.seen.insert(agent.to_string(), ts);

        if all_idle {
            self.quiet = Some(end);
        }
    }
}

/// Changes no agent needs any more go; `MAX_LOG` at most.
fn trim(state: &mut State) {
    if let Some(oldest) = state.seen.values().min().copied() {
        state.log.retain(|change| change.ts > oldest);
    }

    let count = state.log.len();

    if count > MAX_LOG {
        state.log.drain(..count - MAX_LOG);
    }
}

/// Files of the changes in LOG after SINCE by WHO (None: the owner), merged per path.
fn merged(dir: &Path, log: &[&Change]) -> Vec<File> {
    let mut by_path: BTreeMap<String, File> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();

    for change in log {
        let diff = git(
            dir,
            &[
                "diff",
                "-U0",
                "-w",
                "--no-color",
                "--no-ext-diff",
                "--no-renames",
                &change.from,
                &change.to,
            ],
            None,
        )
        .unwrap_or_default();

        for file in files(&diff) {
            merge_file_ranges(&mut by_path, &mut order, file);
        }
    }

    order
        .into_iter()
        .filter_map(|path| by_path.remove(&path))
        .filter(|file| file.new || file.gone || file.add + file.del > 0)
        .collect()
}

fn merge_file_ranges(by_path: &mut BTreeMap<String, File>, order: &mut Vec<String>, file: File) {
    if let Some(known) = by_path.get_mut(&file.path) {
        known.add += file.add;
        known.del += file.del;
        known.gone = file.gone;
        known.ranges.extend(file.ranges);
        known.ranges.sort_unstable();
        known.ranges.dedup();
    } else {
        order.push(file.path.clone());
        by_path.insert(file.path.clone(), file);
    }
}

/// The note for AGENT: changes in LOG after SINCE not by AGENT. None: 0 changes.
fn note(dir: &Path, log: &[Change], since: u64, agent: &str, mode: Mode) -> Option<Note> {
    let fresh: Vec<&Change> = log
        .iter()
        .filter(|change| change.ts > since && change.by.as_deref() != Some(agent))
        .collect();

    // groups: the owner first, then the agents in the order of their 1st change
    let mut groups: Vec<Option<String>> = Vec::new();

    if fresh.iter().any(|change| change.by.is_none()) {
        groups.push(None);
    }

    for change in &fresh {
        if change.by.is_some() && !groups.contains(&change.by) {
            groups.push(change.by.clone());
        }
    }

    let mut text = String::from(
        "[codehead: changes in this worktree since your last turn, not made by you. Read a file again before you edit it.]\n",
    );
    let mut summary: Vec<String> = Vec::new();

    append_contributor_notes(dir, mode, &fresh, &groups, &mut text, &mut summary);

    if summary.is_empty() {
        return None;
    }

    text.push_str("[end of changes]");

    Some(Note {
        summary: summary.join(" · "),
        text,
    })
}

fn append_contributor_notes(
    dir: &Path,
    mode: Mode,
    fresh: &[&Change],
    groups: &[Option<String>],
    text: &mut String,
    summary: &mut Vec<String>,
) {
    for group in groups {
        let changes: Vec<&Change> = fresh.iter().copied().filter(|change| change.by == *group).collect();
        let files = merged(dir, &changes);
        if files.is_empty() {
            continue;
        }

        let who = group
            .as_ref()
            .map_or_else(|| "owner".to_string(), |agent| format!("@{agent}"));

        let _ = writeln!(text, "{who}:");

        for file in &files {
            let _ = writeln!(text, "- {}", file.label());
        }

        let mut shown: Vec<String> = files.iter().take(3).map(File::label).collect();

        if files.len() > 3 {
            shown.push(format!("+{} more", files.len() - 3));
        }

        summary.push(format!("{who}: {}", shown.join(", ")));

        if group.is_none() && mode == Mode::Diff {
            let (from, to) = (&changes[0].from, &changes[changes.len() - 1].to);

            // 1 owner span: its diff; several (agents between): each in turn
            let lines = change_diffs(dir, &changes);

            let total = lines.len();

            text.push_str("owner diff:\n```diff\n");

            append_diff_lines(text, &lines);

            text.push_str("```\n");

            append_diff_remainder(text, &changes, from, to, total);
        }
    }
}

fn append_diff_remainder(text: &mut String, changes: &[&Change], from: &String, to: &String, total: usize) {
    if total > MAX_DIFF_LINES {
        let _ = write!(text, "… {} more lines", total - MAX_DIFF_LINES);

        if changes.len() == 1 {
            let _ = write!(text, ": git diff {from} {to}");
        }

        text.push('\n');
    }
}

fn append_diff_lines(text: &mut String, lines: &[String]) {
    for line in lines.iter().take(MAX_DIFF_LINES) {
        text.push_str(line);
        text.push('\n');
    }
}

#[cfg(test)]
#[path = "edits_tests.rs"]
mod tests;

fn change_diffs(dir: &Path, changes: &[&Change]) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();

    for change in changes {
        let diff = git(
            dir,
            &[
                "diff",
                "-w",
                "-U2",
                "--no-color",
                "--no-ext-diff",
                &change.from,
                &change.to,
            ],
            None,
        )
        .unwrap_or_default();

        lines.extend(diff.lines().map(str::to_string));
    }

    lines
}
