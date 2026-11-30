//! "commit all" on a checkout that several threads share (main, a worktree): 1 commit per thread.
//! Each uncommitted file goes to the thread that wrote it last: a file tool call of its agents
//! (Edit, Write) counts before the end of a turn whose tree changed the file
//! (`engine::edits::own_paths`: on a shared checkout it holds what others wrote meanwhile). A
//! file 0 thread wrote (the owner's): the shipping thread's.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::engine::store::{self, Kind};

/// File tool calls: their input names the file they write.
const FILE_TOOLS: [&str; 4] = ["Edit", "Write", "MultiEdit", "NotebookEdit"];

/// The evidence that a thread wrote a file. A file tool call outranks a turn's tree, then the
/// later one wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Mark {
    pub tool: bool,
    /// Unix ms.
    pub at: u64,
}

/// A thread on the checkout and the files it wrote (from the top dir).
#[derive(Debug, Default)]
pub(crate) struct Claim {
    pub id: String,
    pub files: HashMap<String, Mark>,
}

/// The files of 1 commit: those thread ID wrote.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Group {
    pub id: String,
    pub files: Vec<String>,
}

/// DIRTY split among CLAIMS: the other threads' groups (0 empty, in CLAIMS order), last
/// SHIPPER's (it can be empty). A tie goes to SHIPPER.
pub(crate) fn split(dirty: &[String], shipper: &str, claims: &[Claim]) -> Vec<Group> {
    let mut groups: Vec<Group> = claims
        .iter()
        .filter(|claim| claim.id != shipper)
        .map(|claim| Group {
            id: claim.id.clone(),
            files: Vec::new(),
        })
        .collect();

    groups.push(Group {
        id: shipper.to_string(),
        files: Vec::new(),
    });

    for file in dirty {
        let writer = claims
            .iter()
            .filter_map(|claim| Some((*claim.files.get(file)?, claim.id == shipper, claim.id.as_str())))
            .max()
            .map_or(shipper, |(_, _, id)| id);

        if let Some(group) = groups.iter_mut().find(|group| group.id == writer) {
            group.files.push(file.clone());
        }
    }

    groups.retain(|group| group.id == shipper || !group.files.is_empty());
    groups
}

/// The groups of 1 ship of thread SHIPPER in its checkout TOP (the top dir).
pub(crate) fn groups(top: &Path, shipper: &str) -> Vec<Group> {
    let claims: Vec<Claim> = store::all()
        .into_iter()
        .filter(|thread| thread.id == shipper || thread.state == "open")
        .filter(|thread| top_dir(&thread.work_dir()).as_deref() == Some(top))
        .map(|thread| claim(top, &thread.id))
        .collect();

    split(&crate::domain::landed::uncommitted(top), shipper, &claims)
}

/// The top dir of the checkout DIR is in, canonical. None: 0 git there.
pub(crate) fn top_dir(dir: &Path) -> Option<PathBuf> {
    let top = crate::infra::git::line(dir, &["rev-parse", "--show-toplevel"])?;

    std::fs::canonicalize(top).ok()
}

/// The files thread ID wrote in TOP: its turns' trees, its file tool calls.
fn claim(top: &Path, id: &str) -> Claim {
    let mut files: HashMap<String, Mark> = crate::engine::edits::own_paths(id)
        .unwrap_or_default()
        .into_iter()
        .map(|(path, at)| (path, Mark { tool: false, at }))
        .collect();

    for event in store::events(id) {
        let Kind::Tool { name, input, .. } = &event.kind else {
            continue;
        };

        let Some(path) = tool_file(top, name, input) else {
            continue;
        };

        let mark = Mark {
            tool: true,
            at: event.ts,
        };
        let known = files.entry(path).or_insert(mark);

        *known = (*known).max(mark);
    }

    Claim {
        id: id.to_string(),
        files,
    }
}

/// The file (from TOP) a call of tool NAME with INPUT writes. None: 0 file tool, a file
/// outside TOP.
fn tool_file(top: &Path, name: &str, input: &serde_json::Value) -> Option<String> {
    if !FILE_TOOLS.contains(&name) {
        return None;
    }

    let path = ["file_path", "notebook_path"]
        .iter()
        .find_map(|key| input.get(key)?.as_str())?;
    let path = Path::new(path);

    // a new file: its dir resolves, the file itself not yet
    let dir = std::fs::canonicalize(path.parent()?).ok()?;
    let inside = dir.join(path.file_name()?);

    Some(inside.strip_prefix(top).ok()?.to_str()?.to_string())
}

/// Stage only FILES (from the top dir TOP), every other change out of the index.
pub(crate) fn stage(top: &Path, files: &[String]) -> Result<(), String> {
    // 0 HEAD yet (a new repo): 0 index to reset
    let _ = crate::domain::changes::git(top, &["reset", "-q"]);

    if files.is_empty() {
        return Ok(());
    }

    let mut list = files.join("\0");

    list.push('\0');
    crate::domain::changes::git_in(
        top,
        &[
            "--literal-pathspecs",
            "add",
            "-A",
            "--pathspec-from-file=-",
            "--pathspec-file-nul",
        ],
        &list,
    )
    .map(|_| ())
}

#[cfg(test)]
#[path = "ship_split_tests.rs"]
mod tests;
