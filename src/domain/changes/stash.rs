//! The stash of a thread: lines the owner took out of the worktree, each with its restore patch. Not a git stash.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub id: String,
    /// The agent's name for it; "" until the agent named it.
    #[serde(default)]
    pub name: String,
    pub path: String,
    /// `11-13 · removed 14`, "" for the whole file.
    #[serde(default)]
    pub lines: String,
    /// Applies forward on the worktree: the lines back.
    pub patch: String,
    /// Who names it (wrote the lines).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    pub ts: u64,
    /// A restore went to an agent.
    #[serde(default)]
    pub restoring: bool,
    /// The agent got asked for a name.
    #[serde(default)]
    pub asked: bool,
}

impl Entry {
    /// The name, else `path:lines`.
    pub(crate) fn title(&self) -> String {
        if self.name.is_empty() {
            self.spot()
        } else {
            self.name.clone()
        }
    }

    /// `src/a.rs:11-13`, `src/a.rs` for the whole file.
    pub(crate) fn spot(&self) -> String {
        if self.lines.is_empty() {
            self.path.clone()
        } else {
            format!("{}:{}", self.path, self.lines)
        }
    }
}

fn path(thread: &str) -> PathBuf {
    crate::engine::store::thread_dir(thread).join("stash.json")
}

pub(crate) fn read(thread: &str) -> Vec<Entry> {
    // host file: the thread dir, 0 agent writes there
    std::fs::read(path(thread))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// EDIT on THREAD's entries under the stash lock: views and agents write the same file. Err: 0 change written.
pub(crate) fn update<T>(thread: &str, edit: impl FnOnce(&mut Vec<Entry>) -> Result<T, String>) -> Result<T, String> {
    let failed = |error: &dyn std::fmt::Display| format!("the stash is not writable: {error}");
    let file = path(thread);
    let _lock = crate::engine::lock(&file.with_extension("lock"), true).map_err(|error| failed(&error))?;
    let before: Vec<Entry> = crate::engine::read_record(&file);
    let mut all = before.clone();
    let done = edit(&mut all)?;

    if all != before {
        let bytes = serde_json::to_vec_pretty(&all).map_err(|error| failed(&error))?;

        crate::engine::write_atomic(&file, &bytes).map_err(|error| failed(&error))?;
    }

    Ok(done)
}

/// An entry whose id FITS leaves the stash. Ok: how many went and how many stay.
pub(crate) fn remove(thread: &str, fits: impl Fn(&str) -> bool) -> Result<(usize, usize), String> {
    update(thread, |all| {
        let before = all.len();

        all.retain(|entry| !fits(&entry.id));
        Ok((before - all.len(), all.len()))
    })
}

/// The stash file's change time (the view re-reads on a change: an agent named an entry).
pub(crate) fn stamp(thread: &str) -> Option<std::time::SystemTime> {
    std::fs::metadata(path(thread))
        .and_then(|metadata| metadata.modified())
        .ok()
}

/// A new id: ms since the epoch, base 36 (short enough to type).
pub(crate) fn new_id() -> String {
    let mut millis = crate::engine::now_ms();
    let mut digits = Vec::new();

    while millis > 0 {
        digits.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(millis % 36) as usize]);
        millis /= 36;
    }

    digits.reverse();
    String::from_utf8(digits).unwrap_or_default()
}

/// The message that asks E's agent for a name (`@agent` first: the thread view routes it).
pub(crate) fn name_ask(entry: &Entry) -> String {
    let at = entry.agent.as_ref().map_or_default(|agent| format!("@{agent} "));
    let patch: Vec<&str> = entry
        .patch
        .lines()
        .filter(|line| !line.starts_with("diff --git") && !line.starts_with("---") && !line.starts_with("+++"))
        .take(60)
        .collect();

    format!(
        "{at}[codehead stash] The owner took `{}` out of the worktree into the stash (entry `{}`). Name the entry: call the codehead MCP tool `stash` (op name) with id `{}` and 2-6 words on what these lines do. Nothing else: 0 file changes, 0 restore.\n\n```diff\n{}\n```",
        entry.spot(),
        entry.id,
        entry.id,
        patch.join("\n")
    )
}

/// The message that asks an agent to put E back (`@agent` first: E's agent).
pub(crate) fn restore_ask(entry: &Entry) -> String {
    let at = entry.agent.as_ref().map_or_default(|agent| format!("@{agent} "));

    format!(
        "{at}[codehead stash] Restore the stash entry “{}” (`{}`, id `{}`) at its original location: apply the patch below from the worktree root (`git apply`); it fails: `git apply -C1` (its context can hold the spot of an other stash entry). It may not apply cleanly: the code around it changed since. On any conflict or doubt, ask the owner how to resolve it before you change anything; never guess. When the lines are back, call the codehead MCP tool `stash` (op restored) with id `{}`.\n\n```diff\n{}\n```",
        entry.title(),
        entry.spot(),
        entry.id,
        entry.id,
        entry.patch.trim_end()
    )
}

/// MCP `stash` op name: entry ID of THREAD gets NAME.
pub(crate) fn set_name(thread: &str, id: &str, name: &str) -> Result<String, String> {
    let name = name
        .trim()
        .lines()
        .next()
        .unwrap_or_default()
        .trim()
        .trim_matches('"')
        .to_string();
    if name.is_empty() {
        return Err("empty name".into());
    }

    update(thread, |all| {
        let entry = all
            .iter_mut()
            .find(|entry| entry.id == id)
            .ok_or_else(|| format!("0 stash entry {id}"))?;

        entry.name = name.chars().take(60).collect();
        Ok(format!("stash entry {id} named “{}”", entry.name))
    })
}

/// MCP `stash_restored`: entry ID of THREAD is back in the worktree: it leaves the stash.
pub(crate) fn restored(thread: &str, id: &str) -> Result<String, String> {
    if remove(thread, |entry| entry == id)?.0 == 0 {
        return Err(format!("0 stash entry {id}"));
    }

    Ok(format!("stash entry {id} removed"))
}

#[cfg(test)]
#[path = "stash_tests.rs"]
mod tests;
