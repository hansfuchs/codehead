//! Sequences: the steps an agent takes for a kind of task (default, bug fix, thorough, ...).
//!
//! - step: 1 Markdown file, front matter (`description`, `gate`, `done`, `needs`) + the
//!   instruction text. Its file stem is its name. Sequences share steps: an edit reaches each sequence.
//! - sequence: 1 TOML file, `[[step]]` nodes in order. A node uses a step (`use`) or holds a one-off
//!   text (`text`); `gate`, `loop`, `label`, `note` per node. Every step runs on the agent the
//!   sequence belongs to, or on its guest (`agent`); roles are gone: an old `role` key gives a
//!   warning, 0 effect.
//! - layers, the last wins per name: built-in (in the binary) → user (`<config>/sequences`,
//!   `<config>/steps`) → repo (`<repo>/.codehead/sequences`, `.codehead/steps`). An edit of a built-in
//!   writes a user file over it; reset removes that file.
//! - an agent's sequence (`SequenceState` in `thread.json`, 1 per agent of a thread): the current node,
//!   loop rounds, a wait (gate, loop max), a queued switch. The host moves it: the agent reports
//!   a step done (`sequence` op step), the owner answers gates, skips, jumps, switches.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

mod extend;
pub(crate) mod run;

#[cfg(test)]
#[path = "sequences_fixture_tests.rs"]
pub(crate) mod fixtures;

/// Where a step or a sequence comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Layer {
    #[default]
    Builtin,
    User,
    Repo,
}

impl Layer {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Layer::Builtin => "built-in",
            Layer::User => "user",
            Layer::Repo => "repo",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Step {
    /// File stem: letters, digits, `-`, `_`.
    pub name: String,
    pub description: String,
    /// A `role:` line of an old step file: 0 effect (the step runs on the sequence's agent), a warning.
    pub old_role: Option<String>,
    pub gate: bool,
    /// Exit criteria.
    pub done: String,
    /// What the agent of the step needs: `skill:<name>`, `mcp:<server>`, `harness:<name>`.
    pub needs: Vec<String>,
    /// What codehead runs after the step (`checks`, `tests`, `lint`, … of `checks.toml`, or a
    /// command): its exit code decides done, not the agent.
    pub check: String,
    pub text: String,
    pub layer: Layer,
    /// A user / repo file over a built-in of the same name.
    pub edited: bool,
}

/// A node's gate: `gate = true` / `false`, or `gate = { changes = "plan" }` (more outcomes than
/// approve → next: outcome → node id).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Gate {
    Flag(bool),
    Edges(BTreeMap<String, String>),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Loop {
    /// Node id the loop goes back to (a node above).
    pub to: String,
    /// Exit criteria of the loop: false → back to TO.
    #[serde(default)]
    pub until: String,
    #[serde(default = "three")]
    pub max: u32,
}

fn three() -> u32 {
    3
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Node {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, rename = "use", skip_serializing_if = "Option::is_none")]
    pub uses: Option<String>,
    /// One-off step: its instruction text (0 `use`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Sequence-specific text after the step's text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// An old sequence file's node role: 0 effect, a warning; never written again.
    #[serde(default, skip_serializing)]
    pub role: Option<String>,
    /// A guest: the agent that runs this step in place of the sequence's own agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<String>,
    /// Over the step's `check`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate: Option<Gate>,
    #[serde(default, rename = "loop", skip_serializing_if = "Option::is_none")]
    pub loops: Option<Loop>,
    /// A kind's node in the sequence it extends: before / after the node with this id (or step).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// check / if / gate fields (0: an agent's step).
    #[serde(flatten)]
    pub kinds: Kinds,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Sequence {
    /// File stem.
    #[serde(skip)]
    pub slug: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// A kind: the sequence it adds its nodes to (`before` / `after` a node, else at the end).
    /// Resolved at load: the loaded sequence holds every node, 0 `extends`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extends: Option<String>,
    /// An old sequence file's roles: 0 effect, never written again.
    #[serde(default, skip_serializing)]
    pub roles: Vec<String>,
    /// Minutes a run may take; past them, the run waits on the owner between 2 steps. None: no budget.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_minutes: Option<u32>,
    #[serde(default, rename = "step")]
    pub steps: Vec<Node>,
    #[serde(skip)]
    pub layer: Layer,
    #[serde(skip)]
    pub edited: bool,
}

/// A node with its step filled in: what the runtime and the views use.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Resolved {
    /// Node id: `id`, else `use`, else `step-N` (unique: `-2`, `-3` on repeats).
    pub id: String,
    pub title: String,
    /// The shared step it uses (None: one-off).
    pub step: Option<String>,
    pub text: String,
    pub done: String,
    /// What codehead runs after the step (empty: 0 check).
    pub check: String,
    pub gate: bool,
    /// Gate outcomes besides approve → next: (outcome, node index).
    pub edges: Vec<(String, usize)>,
    /// Loop: (target index, until, max).
    pub loops: Option<(usize, String, u32)>,
    pub needs: Vec<String>,
    /// Problems: a missing step, a loop / edge target that is not there.
    pub errors: Vec<String>,
    pub kind: Kind,
    /// An if step's facts and targets.
    pub branch: Option<Branch>,
    /// The step ends with a verdict (pass / fail + findings).
    pub verdict: bool,
    /// Its guest agent, 0 `@` (empty: the sequence's own agent).
    pub agent: String,
    /// An action step's job (`pr`, `draft-pr`); the host writes its text.
    pub act: String,
    /// A gate's `skip_when`, as the rail tags it: `checks passed`, `2 facts hold` (empty: 0).
    pub skip: String,
}

// ---------- steps: Markdown + front matter ----------

// ---------- layers ----------

const BUILTIN_STEPS: &[(&str, &str)] = &[
    ("scrutinize-task", include_str!("builtin/steps/scrutinize-task.md")),
    ("open-questions", include_str!("builtin/steps/open-questions.md")),
    ("reproduce", include_str!("builtin/steps/reproduce.md")),
    ("investigate", include_str!("builtin/steps/investigate.md")),
    ("options", include_str!("builtin/steps/options.md")),
    ("plan", include_str!("builtin/steps/plan.md")),
    ("scrutinize-plan", include_str!("builtin/steps/scrutinize-plan.md")),
    ("owner-gate", include_str!("builtin/steps/owner-gate.md")),
    ("implement", include_str!("builtin/steps/implement.md")),
    ("verify", include_str!("builtin/steps/verify.md")),
    ("peer-review", include_str!("builtin/steps/peer-review.md")),
    ("review-diff", include_str!("builtin/steps/review-diff.md")),
    ("address-review", include_str!("builtin/steps/address-review.md")),
    ("measure", include_str!("builtin/steps/measure.md")),
    ("write-up", include_str!("builtin/steps/write-up.md")),
    ("report", include_str!("builtin/steps/report.md")),
    ("checks", include_str!("builtin/steps/checks.md")),
    ("ship-gate", include_str!("builtin/steps/ship-gate.md")),
    ("audit", include_str!("builtin/steps/audit.md")),
];

/// The default pipeline first: every thread runs it; the kinds only add steps to it.
const BUILTIN_SEQUENCES: &[(&str, &str)] = &[
    ("default", include_str!("builtin/sequences/default.toml")),
    ("bug-fix", include_str!("builtin/sequences/bug-fix.toml")),
    ("thorough", include_str!("builtin/sequences/thorough.toml")),
    ("audit", include_str!("builtin/sequences/audit.toml")),
];

/// The dir of sequence files in a layer.
pub(crate) const SEQUENCES: &str = "sequences";

/// Its name before the rename: still read, a save moves the file out of it.
pub(crate) const OLD_SEQUENCES: &str = "flows";

/// User layer dir: `<shared>/sequences` or `<shared>/steps` (tests: the test data dir).
pub(crate) fn user_dir(kind: &str) -> PathBuf {
    if cfg!(test) {
        return super::data_dir().join("flowcfg").join(kind);
    }

    super::shared_dir().join(kind)
}

/// Repo root of DIR: the nearest dir with `.git` above it.
pub(crate) fn repo_root(dir: &Path) -> Option<PathBuf> {
    dir.ancestors()
        .find(|ancestor| ancestor.join(".git").exists())
        .map(Path::to_path_buf)
}

pub(crate) fn repo_dir(root: &Path, kind: &str) -> PathBuf {
    root.join(".codehead").join(kind)
}

pub(crate) fn dir_of(layer: Layer, kind: &str, repo: Option<&Path>) -> Option<PathBuf> {
    match layer {
        Layer::Builtin => None,
        Layer::User => Some(user_dir(kind)),
        Layer::Repo => repo.map(|root| repo_dir(root, kind)),
    }
}

fn files(dir: &Path, ext: &str) -> Vec<(String, String)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut files: Vec<(String, String)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension()?.to_str()? != ext {
                return None;
            }

            Some((
                path.file_stem()?.to_str()?.to_string(),
                std::fs::read_to_string(&path).ok()?,
            ))
        })
        .collect();

    files.sort();
    files
}

/// Every step and sequence of the layers (built-in, user, repo of REPO), the last layer wins per
/// name. Sequences: built-ins in their order first, then the rest by name.
#[derive(Clone, Debug, Default)]
pub(crate) struct Library {
    pub steps: Vec<Step>,
    pub sequences: Vec<Sequence>,
    /// Files that did not parse: (path, error).
    pub errors: Vec<(String, String)>,
    pub repo: Option<PathBuf>,
}

impl Library {
    /// The layers for work dir DIR (None: built-in + user).
    pub(crate) fn load(dir: Option<&Path>) -> Library {
        let repo = dir.and_then(repo_root);
        let mut lib = Library {
            repo: repo.clone(),
            ..Default::default()
        };

        for (name, text) in BUILTIN_STEPS {
            lib.steps.push(parse_step(name, text));
        }

        for (slug, text) in BUILTIN_SEQUENCES {
            match parse_sequence(slug, text) {
                Ok(sequence) => lib.sequences.push(sequence),
                Err(error) => lib.errors.push((format!("built-in {slug}"), error)),
            }
        }

        let mut layers = vec![(
            Layer::User,
            user_dir("steps"),
            user_dir(OLD_SEQUENCES),
            user_dir(SEQUENCES),
        )];

        if let Some(root) = &repo {
            layers.push((
                Layer::Repo,
                repo_dir(root, "steps"),
                repo_dir(root, OLD_SEQUENCES),
                repo_dir(root, SEQUENCES),
            ));
        }

        load_layers(&mut lib, layers);
        extend::resolve_kinds(&mut lib);

        let builtin = BUILTIN_SEQUENCES.len().min(lib.sequences.len());

        lib.sequences[builtin..].sort_by_key(|sequence| sequence.name.to_lowercase());
        lib.steps.sort_by(|left, right| left.name.cmp(&right.name));

        lib
    }

    pub(crate) fn step(&self, name: &str) -> Option<&Step> {
        self.steps.iter().find(|step| step.name == name)
    }

    /// Sequence by slug, else by name (any case).
    pub(crate) fn sequence(&self, key: &str) -> Option<&Sequence> {
        self.sequences.iter().find(|sequence| sequence.slug == key).or_else(|| {
            self.sequences
                .iter()
                .find(|sequence| sequence.name.eq_ignore_ascii_case(key))
        })
    }

    /// The sequences that use step NAME.
    pub(crate) fn users_of(&self, name: &str) -> Vec<&Sequence> {
        self.sequences
            .iter()
            .filter(|sequence| sequence.steps.iter().any(|node| node.uses.as_deref() == Some(name)))
            .collect()
    }

    pub(crate) fn is_builtin_step(name: &str) -> bool {
        BUILTIN_STEPS.iter().any(|(builtin, _)| *builtin == name)
    }
}

/// Per layer: (layer, steps dir, old sequences dir, sequences dir).
fn load_layers(lib: &mut Library, layers: Vec<(Layer, PathBuf, PathBuf, PathBuf)>) {
    for (layer, steps_dir, old_dir, sequences_dir) in layers {
        load_steps(lib, layer, &steps_dir);

        load_sequences(lib, layer, &old_dir);
        load_sequences(lib, layer, &sequences_dir);
    }
}

fn load_sequences(lib: &mut Library, layer: Layer, sequences_dir: &Path) {
    for (slug, text) in files(sequences_dir, "toml") {
        match parse_sequence(&slug, &text) {
            Ok(sequence) => {
                replace_sequence(lib, layer, &slug, sequence);
            }
            Err(error) => lib
                .errors
                .push((sequences_dir.join(format!("{slug}.toml")).display().to_string(), error)),
        }
    }
}

fn replace_sequence(lib: &mut Library, layer: Layer, slug: &String, mut sequence: Sequence) {
    sequence.layer = layer;

    match lib.sequences.iter().position(|loaded| loaded.slug == *slug) {
        Some(i) => {
            sequence.edited = lib.sequences[i].layer == Layer::Builtin || lib.sequences[i].edited;
            lib.sequences[i] = sequence;
        }
        None => lib.sequences.push(sequence),
    }
}

fn load_steps(lib: &mut Library, layer: Layer, steps_dir: &Path) {
    for (name, text) in files(steps_dir, "md") {
        let mut step = parse_step(&name, &text);

        step.layer = layer;

        match lib.steps.iter().position(|loaded| loaded.name == name) {
            Some(i) => {
                step.edited = lib.steps[i].layer == Layer::Builtin || lib.steps[i].edited;
                lib.steps[i] = step;
            }
            None => lib.steps.push(step),
        }
    }
}

#[cfg(test)]
#[path = "sequences_tests.rs"]
mod tests;

mod format;
pub(crate) use format::*;

mod resolve;
pub(crate) use resolve::*;

mod kinds;
pub(crate) use kinds::{Branch, Else, Kind, Kinds, worker_above};

mod arrive;
pub(crate) use arrive::{Arrive, Finding};

mod save;

mod message;
pub(crate) use message::{OUTLINE_HEAD, step_message};

mod needs;
pub(crate) use needs::warnings;

mod lint;
pub(crate) use lint::lint;

mod blank;
pub(crate) use blank::kind_node;
