//! After an agent's turn: its long comments, its note (once per comment), the owner's line.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::{Edit, Finding, Mode, Repo, Unjudged, rules, scan};

/// Lines a turn may parse (~100 ms).
pub(super) const BUDGET: usize = 4000;
/// More findings in 1 turn: a pull or a generator, 0 note.
const BULK: usize = 20;
/// Time for the history lookups of 1 turn.
const LOOKUPS: Duration = Duration::from_secs(2);
/// Keys kept of comments the agents heard of.
const MAX_SEEN: usize = 512;

/// What the check keeps between turns of a thread (in `edits.json`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Memory {
    /// Keys of comments an agent heard of: never again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    seen: Vec<u64>,
    /// Per agent: the note for its next message.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    notes: BTreeMap<String, String>,
    /// Per agent: (path, key) of the comments its note named, for "kept long" at its next turn end.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    asked: BTreeMap<String, Vec<(String, u64)>>,
    /// Per agent: its running turn's start (unix ms).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    started: BTreeMap<String, u64>,
}

impl Memory {
    /// AGENT's turn starts at TS (unix ms).
    pub(crate) fn start(&mut self, agent: &str, ts: u64) {
        self.started.insert(agent.to_string(), ts);
    }

    /// The note of AGENT's last turns, once.
    pub(crate) fn take_note(&mut self, agent: &str) -> Option<String> {
        self.notes.remove(agent)
    }
}

/// What 1 turn of an agent did.
pub(crate) struct Turn<'memory> {
    pub dir: &'memory Path,
    pub from: &'memory str,
    pub to: &'memory str,
    pub agent: &'memory str,
    /// Per file (from DIR): lines the agent's edit tools added, trimmed; only these count.
    pub own: HashMap<String, HashSet<String>>,
}

/// The check on TURN: the agent's note goes into MEMORY, the owner's line comes back.
pub(crate) fn after_turn(turn: &Turn, memory: &mut Memory, mode: Mode) -> Option<String> {
    let started = memory.started.remove(turn.agent).unwrap_or_default();

    if mode == Mode::Off {
        return None;
    }

    let kept = kept(turn, memory);

    let (found, mut unchecked) = if turn.from == turn.to {
        (Vec::new(), 0)
    } else {
        turn_findings(turn)
    };

    let mut new: Vec<(String, Finding)> = found
        .into_iter()
        .filter(|(path, finding)| !memory.seen.contains(&key(path, &finding.prose)))
        .collect();
    let mut parts = Vec::new();

    if new.len() > BULK {
        parts.push(format!(
            "{} long comments, too many to ask about (a pull or a generator?)",
            new.len()
        ));
        new.clear();
    }

    let history = History {
        rev: "HEAD",
        until: (started > 0).then(|| (started / 1000).to_string()),
    };

    unchecked += not_restored(turn.dir, &mut new, &history, Some(Instant::now() + LOOKUPS));

    if !new.is_empty() {
        let places: Vec<String> = new
            .iter()
            .map(|(path, finding)| format!("{path}:{} ({})", finding.line + 1, finding.size()))
            .collect();

        parts.push(format!("long: {}", places.join(", ")));
        remember(memory, turn.agent, &new);
    }

    if !kept.is_empty() {
        parts.push(format!("kept long {}", kept.join(", ")));
    }

    if unchecked > 0 {
        parts.push(format!("{unchecked} not checked: too large for 1 turn"));
    }

    (!parts.is_empty()).then(|| format!("comments: {}", parts.join(" · ")))
}

/// The findings of TURN on lines its agent's edit tools added, and the files left unchecked.
fn turn_findings(turn: &Turn) -> (Vec<(String, Finding)>, usize) {
    if turn.own.is_empty() {
        return (Vec::new(), 0);
    }

    let mut args = vec!["diff", "-U0", "--no-renames", "--relative"];

    args.extend(crate::infra::git::OWN_DIFF);
    args.extend([turn.from, turn.to]);

    let Ok(diff) = crate::infra::git::run(turn.dir, &args, None, None) else {
        return (Vec::new(), 0);
    };

    let repo = Repo::read(turn.dir);
    let (found, unjudged) = diff_findings(turn.dir, &diff, &repo, BUDGET, &|path| turn.own.contains_key(path));

    let found = found
        .into_iter()
        .filter(|(path, finding)| {
            let line = text_of(turn.dir, path)
                .lines()
                .nth(finding.line)
                .map(str::trim)
                .map(String::from);

            turn.own
                .get(path)
                .is_some_and(|lines| line.is_some_and(|line| lines.contains(&line)))
        })
        .collect();

    let unchecked = unjudged.iter().filter(|(_, why)| *why == Unjudged::Budget).count();

    (found, unchecked)
}

/// Long comments per file, and the files left unjudged.
pub(super) type Results = (Vec<(String, Finding)>, Vec<(String, Unjudged)>);

/// Where a comment's text counts as old: in commits of REV (before UNTIL, unix s).
pub(super) struct History<'rev> {
    pub rev: &'rev str,
    pub until: Option<String>,
}

/// Findings of a `git diff -U0` DIFF in DIR's files JUDGED, but prose it removed anywhere (moved), and unjudged files.
pub(super) fn diff_findings(
    dir: &Path,
    diff: &str,
    repo: &Repo,
    mut budget: usize,
    judged: &dyn Fn(&str) -> bool,
) -> Results {
    let removed = removed_prose(diff);
    let changed = changed_lines(diff);
    let mut found = Vec::new();
    let mut unjudged = Vec::new();

    // others' files would spend the parse budget
    for (path, added) in crate::engine::density::added_lines(diff)
        .into_iter()
        .filter(|(path, _)| judged(path))
    {
        let Some(text) = crate::infra::agent_files::read_text(dir, &path) else {
            continue;
        };

        let changed = changed.get(&path);
        let edit = |i: usize| match (
            added.contains(&(i + 1)),
            changed.is_some_and(|lines| lines.contains(&(i + 1))),
        ) {
            (false, _) => Edit::Kept,
            (true, false) => Edit::Added,
            (true, true) => Edit::Changed,
        };

        match scan(&path, &text, &edit, repo, &mut budget) {
            Ok(findings) => found.extend(
                findings
                    .into_iter()
                    .filter(|finding| !removed.contains(&finding.prose))
                    .map(|finding| (path.clone(), finding)),
            ),
            Err(why) => unjudged.push((path, why)),
        }
    }

    (found, unjudged)
}

/// Drops from FOUND what HISTORY holds; past DEADLINE drops the rest and returns their count.
pub(super) fn not_restored(
    dir: &Path,
    found: &mut Vec<(String, Finding)>,
    history: &History,
    deadline: Option<Instant>,
) -> usize {
    let mut late = 0;

    found.retain(|(path, finding)| {
        if deadline.is_some_and(|deadline| Instant::now() > deadline) {
            late += 1;
            return false;
        }

        !in_history(dir, path, &text_of(dir, path), finding, history)
    });

    late
}

/// Per file of DIFF: new-side lines (1-based) that replace removed ones, pair by pair per hunk.
fn changed_lines(diff: &str) -> HashMap<String, HashSet<usize>> {
    let mut files: HashMap<String, HashSet<usize>> = HashMap::new();
    let mut path = None;

    for line in diff.lines() {
        if let Some(name) = line.strip_prefix("+++ ") {
            path = crate::infra::git::header_path(name);
            continue;
        }

        let (Some(path), Some(hunk)) = (&path, line.strip_prefix("@@ -")) else {
            continue;
        };

        let side = |text: &str| -> (usize, usize) {
            let mut numbers = text.split(',').map(|number| number.parse().unwrap_or(0));

            (numbers.next().unwrap_or(0), numbers.next().unwrap_or(1))
        };

        let mut sides = hunk.split(' ');
        let (_, removed) = side(sides.next().unwrap_or(""));
        let (first, added) = side(sides.next().and_then(|new| new.strip_prefix('+')).unwrap_or(""));

        files
            .entry(path.clone())
            .or_default()
            .extend(first..first + removed.min(added));
    }

    files
}

fn text_of(dir: &Path, path: &str) -> String {
    crate::infra::agent_files::read_text(dir, path).unwrap_or_default()
}

/// The prose of every line DIFF removed, joined: a comment moved within the diff is in it.
fn removed_prose(diff: &str) -> String {
    let lines: Vec<&str> = diff
        .lines()
        .filter(|line| {
            !line.starts_with("--- a/") && !line.starts_with("--- \"a/") && !line.starts_with("--- /dev/null")
        })
        .filter_map(|line| line.strip_prefix('-'))
        .map(rules::bare)
        .collect();

    rules::collapse(&lines.join(" "))
}

/// FINDING's lines as they are in a commit of HISTORY: restored or pulled text, not the agent's.
fn in_history(dir: &Path, path: &str, text: &str, finding: &Finding, history: &History) -> bool {
    let lines: Vec<&str> = text
        .split('\n')
        .skip(finding.line)
        .take(finding.last + 1 - finding.line)
        .collect();
    let block = lines.join("\n");
    let block = block.trim();
    if block.is_empty() {
        return false;
    }

    let pickaxe = format!("-S{block}");
    let until = history.until.as_ref().map(|until| format!("--until=@{until}"));
    let mut args = vec!["log", "-n1", "--format=%h", pickaxe.as_str()];

    args.extend(until.as_deref());
    args.extend([history.rev, "--", path]);

    crate::infra::git::run(dir, &args, None, None).is_ok_and(|out| !out.trim().is_empty())
}

/// The comments AGENT's last note named that are still long now (`path:line`).
fn kept(turn: &Turn, memory: &mut Memory) -> Vec<String> {
    // the note waits for a message: the agent has not heard it yet
    if memory.notes.contains_key(turn.agent) {
        return Vec::new();
    }

    let asked = memory.asked.remove(turn.agent).unwrap_or_default();
    let repo = Repo::read(turn.dir);
    let mut kept = Vec::new();

    for (path, wanted) in asked {
        let text = text_of(turn.dir, &path);

        // 1 known file: its size is no reason to stay silent
        let mut budget = usize::MAX;
        let findings = scan(&path, &text, &|_| Edit::Added, &repo, &mut budget).unwrap_or_default();

        if let Some(finding) = findings.iter().find(|finding| key(&path, &finding.prose) == wanted) {
            kept.push(format!("{path}:{}", finding.line + 1));
        }
    }

    kept
}

/// NEW goes into AGENT's note and the keys it heard of.
fn remember(memory: &mut Memory, agent: &str, new: &[(String, Finding)]) {
    let note = memory.notes.entry(agent.to_string()).or_default();

    if note.is_empty() {
        note.push_str("[codehead] comments: shorten each comment you added below to 1 line, the why the code cannot show. Do not join its lines into 1 long line. Keep one long only when the owner asked for it or a tool reads it. Do not report it.");
    }

    for (path, finding) in new {
        let key = key(path, &finding.prose);

        let _ = write!(note, "\n- {path}:{}: {}", finding.line + 1, finding.size());

        memory.seen.push(key);
        memory
            .asked
            .entry(agent.to_string())
            .or_default()
            .push((path.clone(), key));
    }

    let over = memory.seen.len().saturating_sub(MAX_SEEN);

    memory.seen.drain(..over);
}

/// A comment's key: its file and prose (FNV-1a), so a change to the code under it keeps it.
fn key(path: &str, prose: &str) -> u64 {
    format!("{path}\0{prose}")
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
}

#[cfg(test)]
#[path = "comments_turn_tests.rs"]
mod tests;
