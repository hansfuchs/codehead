//! What each tool call changed: the thread's checkouts compared after the call with how the call
//! before it left them. That holds for any tool, `sed` as well as an edit tool. The copies of the
//! files go into a git object folder of the thread, never into the repo.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::edits;
use super::store::effect::{Effect, Head};
use super::store::{self, Kind, outputs};
use crate::domain::outcome::command;

mod head;
pub(crate) mod patches;
mod ran;

/// A comparison that takes longer: after `SLOW_CALLS` in a row 1 per turn.
const SLOW: Duration = Duration::from_millis(150);
const SLOW_CALLS: u8 = 3;
/// Tools that only read.
const READS: [&str; 9] = [
    "Read",
    "Grep",
    "Glob",
    "WebFetch",
    "WebSearch",
    "ToolSearch",
    "TodoWrite",
    "AskUserQuestion",
    "BashOutput",
];

/// The file of an agent's stand-in notes, in its private temp dir.
pub(crate) const RAN_NOTES: &str = "ran.jsonl";

/// A folder, the tree its files had before, the files that differ.
type Changed = (PathBuf, String, Vec<String>);

/// A checkout as the last comparison saw it.
#[derive(Clone)]
struct Seen {
    tree: String,
    head: String,
}

/// The files 1 row of the chat changes: all calls between 2 messages of an agent, or 1 call
/// whose changes are not the agent's own hand (a formatter, a subagent).
struct Row {
    name: String,
    /// Each checkout before the row's first change, the paths it changed since.
    from: HashMap<PathBuf, (String, BTreeSet<String>)>,
}

struct Running {
    agent: String,
    command: String,
    /// Its own row: a formatter, a subagent.
    alone: bool,
    reads: bool,
    started: u64,
}

#[derive(Default)]
pub(crate) struct Effects {
    seen: HashMap<PathBuf, Seen>,
    /// Per agent: the row of its open stretch.
    rows: HashMap<String, Row>,
    running: HashMap<String, Running>,
    slow: u8,
    /// Rows so far, for their names.
    count: u32,
}

/// The thread whose checkouts are compared.
pub(crate) struct Site<'a> {
    pub id: &'a str,
    /// Its checkouts, its own first.
    pub dirs: &'a [PathBuf],
    /// The agents at work.
    pub busy: &'a [String],
}

/// KIND says something to `Effects::event`: 0 thread read for the rest.
pub(crate) fn counts(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::TurnStart
            | Kind::Text { .. }
            | Kind::Tool { .. }
            | Kind::ToolResult { .. }
            | Kind::TurnEnd { .. }
            | Kind::Leave
    )
}

impl Effects {
    /// KIND of AGENT, before it goes in the log: what it changed, to log first.
    pub(crate) fn event(&mut self, site: &Site, agent: &str, kind: &Kind) -> Vec<Effect> {
        match kind {
            Kind::TurnStart => self.start(site, agent),
            Kind::Text { .. } if !self.once_per_turn() => {
                self.rows.remove(agent);
            }
            Kind::Tool { id, name, input } => self.begin(site, agent, id, name, input),
            Kind::ToolResult { id, .. } => return self.ended(site, id).into_iter().collect(),
            Kind::TurnEnd { .. } | Kind::Leave => return self.turn_ended(site, agent),
            _ => {}
        }

        Vec::new()
    }

    fn once_per_turn(&self) -> bool {
        self.slow >= SLOW_CALLS
    }

    /// Edits between turns are the owner's: never on a call's row.
    fn start(&mut self, site: &Site, agent: &str) {
        self.rows.remove(agent);
        Effects::forget_ran(site, agent);

        if self.running.is_empty() {
            self.seen.clear();
        }

        for dir in site.dirs {
            self.look(site, dir);
        }
    }

    /// A checkout not seen yet, as it is now.
    fn look(&mut self, site: &Site, dir: &Path) {
        if self.seen.contains_key(dir) {
            return;
        }

        if let Some(seen) = now(site.id, dir) {
            self.seen.insert(dir.to_path_buf(), seen);
        }
    }

    fn begin(&mut self, site: &Site, agent: &str, id: &str, name: &str, input: &Value) {
        let command = input["command"].as_str().unwrap_or_default();

        // a checkout that joined the thread with this call
        for dir in site.dirs {
            self.look(site, dir);
        }

        self.running.insert(
            id.to_string(),
            Running {
                agent: agent.to_string(),
                command: command.to_string(),
                alone: command::formatter(command).is_some() || super::subagents::is_sub_tool(name),
                reads: READS.contains(&name),
                started: crate::engine::now_ms(),
            },
        );
    }

    fn ended(&mut self, site: &Site, id: &str) -> Option<Effect> {
        let call = self.running.remove(id)?;
        let ran = self.ran_of(site, &call);
        let saw_runs = !ran.is_empty();

        let only_ran = || {
            saw_runs.then(|| Effect {
                id: id.to_string(),
                ..Effect::default()
            })
        };

        if call.reads || self.once_per_turn() {
            return only_ran().map(|effect| Effect { ran, ..effect });
        }

        let started = Instant::now();
        let effect = self.compare(site, &call, id).or_else(only_ran);

        self.slow = if started.elapsed() > SLOW { self.slow + 1 } else { 0 };

        effect.map(|effect| Effect {
            others: others(site, &call.agent),
            ran,
            ..effect
        })
    }

    /// The last comparison of a turn: with slow ones it is the only one. Calls the turn cut keep
    /// what the stand-in saw of them; the files go to the last.
    fn turn_ended(&mut self, site: &Site, agent: &str) -> Vec<Effect> {
        let whole = self.once_per_turn();
        let cut: Vec<String> = self
            .running
            .iter()
            .filter(|(_, call)| call.agent == agent)
            .map(|(id, _)| id.clone())
            .collect();
        let mut last = None;

        // all still running: a run that fits 2 of them goes to neither
        let mut effects: Vec<Effect> = cut
            .iter()
            .filter_map(|id| Some((id, self.ran_of(site, self.running.get(id)?))))
            .filter(|(_, ran)| !ran.is_empty())
            .map(|(id, ran)| Effect {
                id: id.clone(),
                ran,
                ..Effect::default()
            })
            .collect();

        for id in cut {
            last = self.running.remove(&id).map(|call| (call, id)).or(last);
        }

        self.rows.remove(agent);

        let Some((call, id)) = last.or_else(|| whole.then(|| (Running::nameless(agent), String::new()))) else {
            return effects;
        };

        let started = Instant::now();
        let compared = self.compare(site, &call, &id);

        // a fast look at the whole turn: the calls get their own comparison again
        if started.elapsed() <= SLOW {
            self.slow = 0;
        }

        // the last call's runs and the files are 1 effect
        let ran = effects
            .pop_if(|effect| effect.id == id)
            .map_or_default(|effect| effect.ran);

        let merged = match compared {
            Some(effect) => Some(Effect {
                others: others(site, agent),
                turn: whole,
                ran,
                ..effect
            }),
            None => (!ran.is_empty()).then(|| Effect {
                id,
                ran,
                ..Effect::default()
            }),
        };

        effects.extend(merged);

        effects
    }

    /// What differs in SITE since the last comparison: it counts as CALL's. None: nothing.
    fn compare(&mut self, site: &Site, call: &Running, id: &str) -> Option<Effect> {
        let mut changed: Vec<Changed> = Vec::new();
        let mut head = None;

        for dir in site.dirs {
            let (moved, files) = self.compare_dir(site, dir, call);

            head = moved.or(head);
            changed.extend(files);
        }

        let mut effect = Effect {
            id: id.to_string(),
            head,
            ..Effect::default()
        };

        if !changed.is_empty() {
            self.add(site, call, changed, &mut effect);
        }

        (!effect.files.is_empty() || effect.head.is_some()).then_some(effect)
    }

    /// What differs in DIR: the commit it is at, the files that are the agent's work.
    fn compare_dir(&mut self, site: &Site, dir: &Path, call: &Running) -> (Option<Head>, Option<Changed>) {
        let takes = command::takes(&call.command);

        let Some(now) = now(site.id, dir) else {
            return (None, None);
        };
        let Some(before) = self.seen.insert(dir.to_path_buf(), now.clone()) else {
            return (None, None);
        };

        let mut paths = patches::changed(site.id, dir, &before.tree, &now.tree);
        let mut head = None;

        if before.head != now.head || takes {
            head = head::read(dir, &call.command, &before.head, &now.head, &paths);
        }

        // git's files are not the agent's work, but its own edits may be gone with them
        if takes {
            let own = self.rows.get(&call.agent).and_then(|row| row.from.get(dir));

            paths.retain(|path| own.is_some_and(|(_, paths)| paths.contains(path)));
        }

        let files = (!paths.is_empty()).then(|| (dir.to_path_buf(), before.tree, paths));

        (head, files)
    }

    /// CHANGED joins the row of CALL: EFFECT gets all the row changed until now.
    fn add(&mut self, site: &Site, call: &Running, changed: Vec<Changed>, effect: &mut Effect) {
        self.count += 1;

        let fresh = Row {
            name: format!("{}-{}", super::now_ms(), self.count),
            from: HashMap::new(),
        };
        let mut own = None;

        let row = if call.alone {
            own.insert(fresh)
        } else {
            self.rows.entry(call.agent.clone()).or_insert(fresh)
        };

        for (dir, before, paths) in changed {
            row.from.entry(dir).or_insert((before, BTreeSet::new())).1.extend(paths);
        }

        let known = site
            .dirs
            .iter()
            .filter_map(|dir| Some((dir, row.from.get(dir)?, self.seen.get(dir)?)));
        let mut patch = String::new();

        for (dir, (from, paths), seen) in known {
            let root = root_of(site, dir);
            let diff = patches::net(site.id, (dir, &root), [from, &seen.tree], paths);

            effect.files.extend(patches::touched(&diff, paths, &root));
            patch.push_str(&diff);
        }

        effect.row.clone_from(&row.name);

        let kept = patches::cap(&patch);

        if let Err(error) = outputs::write(site.id, &patch_name(&row.name), outputs::mask(&kept).as_bytes()) {
            eprintln!("patch: {error}");
        }
    }
}

/// What stands before a path of DIR: nothing for the thread's own checkout.
fn root_of(site: &Site<'_>, dir: &Path) -> String {
    if *dir == site.dirs[0] {
        String::new()
    } else {
        format!("{}/", dir.display())
    }
}

impl Running {
    fn nameless(agent: &str) -> Running {
        Running {
            agent: agent.to_string(),
            command: String::new(),
            alone: false,
            reads: false,
            started: 0,
        }
    }
}

/// The file of ROW's net patch among the thread's kept files.
pub(crate) fn patch_name(row: &str) -> String {
    format!("{row}.patch")
}

fn others(site: &Site, agent: &str) -> Vec<String> {
    site.busy.iter().filter(|name| *name != agent).cloned().collect()
}

fn now(id: &str, dir: &Path) -> Option<Seen> {
    Some(Seen {
        tree: edits::tree_kept(dir, &objects(id))?,
        head: crate::infra::git::line(dir, &["rev-parse", "--verify", "-q", "HEAD"]).unwrap_or_default(),
    })
}

/// The git objects of thread ID's comparisons.
fn objects(id: &str) -> PathBuf {
    store::thread_dir(id).join("objects")
}

#[cfg(test)]
#[path = "effects_tests.rs"]
mod tests;
