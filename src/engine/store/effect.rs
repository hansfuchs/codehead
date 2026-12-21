//! What codehead itself saw of a tool call: the files it left changed, git's HEAD, the programs
//! it ran with their exit codes. An agent's own words and a shell's text prove none of it.

use serde::{Deserialize, Serialize};

use crate::domain::serialization::is_default;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Effect {
    /// The tool call.
    pub id: String,
    /// Its row: calls of 1 row have the same; their net patch is the kept file of this name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub row: String,
    /// What the whole row changed until now: a later effect of the row replaces it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<Touched>,
    /// Other agents at work in the same files meanwhile.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<String>,
    /// Compared once for the whole turn: a comparison takes too long here.
    #[serde(default, skip_serializing_if = "is_default")]
    pub turn: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<Head>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ran: Vec<Ran>,
}

/// A file a row left changed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Touched {
    /// From the top of the thread's checkout; of another one: the full path.
    pub path: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub add: usize,
    #[serde(default, skip_serializing_if = "is_default")]
    pub del: usize,
    #[serde(default, skip_serializing_if = "is_default")]
    pub what: What,
    /// In words, where a diff says little: `was filter.rs`, `now executable`, `only line ends`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum What {
    #[default]
    Edited,
    New,
    Deleted,
    Renamed,
    Binary,
    /// Changed and put back as it was.
    Back,
}

/// What a git command did to the checkout.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Head {
    /// The agent's own commit (else: what git brought into the worktree).
    #[serde(default, skip_serializing_if = "is_default")]
    pub commit: bool,
    /// Commits between HEAD before and after.
    #[serde(default, skip_serializing_if = "is_default")]
    pub commits: usize,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hash: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub subject: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub branch: String,
    /// Files that differ, lines added and removed.
    #[serde(default, skip_serializing_if = "is_default")]
    pub files: usize,
    #[serde(default, skip_serializing_if = "is_default")]
    pub add: usize,
    #[serde(default, skip_serializing_if = "is_default")]
    pub del: usize,
}

/// A program the stand-in saw run (`engine::stand_in`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Ran {
    /// The program and its arguments.
    pub words: Vec<String>,
    pub dir: String,
    pub started: u64,
    pub ended: u64,
    /// None: a signal ended it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<i32>,
    /// It ran inside this other one of the same call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inside: Option<usize>,
}
