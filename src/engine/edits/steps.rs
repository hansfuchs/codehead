//! Each edit of an agent as it was made: `> undo` takes back exactly these, so the owner's lines stay.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::git;
use crate::infra::agent_files::read_regular;

/// A file's bytes; None: there is no such file.
pub(crate) type Content = Option<Vec<u8>>;

/// A file around edits of 1 agent with nobody else's in between.
#[derive(Debug, PartialEq)]
pub(crate) struct Step {
    file: PathBuf,
    before: Content,
    after: Content,
}

/// What 1 agent edits in its turn.
#[derive(Debug, Default)]
pub(crate) struct Steps {
    dir: PathBuf,
    open: HashMap<PathBuf, Content>,
    done: Vec<Step>,
}

/// A step on the disk: its path from the repo's top dir, its contents as git blobs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Kept {
    pub path: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

impl Steps {
    /// FILES of the checkout DIR, as they are before the edit that comes now.
    pub(crate) fn begin(&mut self, dir: &Path, files: &[PathBuf]) {
        self.dir = dir.to_path_buf();
        self.open.extend(files.iter().filter_map(|file| read(dir, file)));
    }

    /// The edit of FILE is done.
    pub(crate) fn ended(&mut self, file: &Path) {
        let Some((file, after)) = read(&self.dir, file) else {
            return;
        };

        let begun = self.open.remove(&file);
        let last = self.done.iter_mut().rfind(|step| step.file == file);

        match (begun, last) {
            // 2 edits at once have 1 start
            (None, Some(last)) => last.after = after,
            (Some(before), Some(last)) if last.after == before => last.after = after,
            (Some(before), _) => self.done.push(Step { file, before, after }),
            (None, None) => {}
        }
    }

    /// Per file its edits changed (from DIR): the lines they added, trimmed.
    pub(crate) fn added_lines(&self) -> HashMap<String, HashSet<String>> {
        let mut added: HashMap<String, HashSet<String>> = HashMap::new();
        let text = |content: &Content| String::from_utf8_lossy(content.as_deref().unwrap_or_default()).into_owned();

        for (path, step) in self.done.iter().filter_map(|step| Some((step.file.to_str()?, step))) {
            let before = text(&step.before);
            let old: HashSet<&str> = before.lines().map(str::trim).collect();
            let new = text(&step.after);

            added.entry(path.to_string()).or_default().extend(
                new.lines()
                    .map(str::trim)
                    .filter(|line| !old.contains(line))
                    .map(String::from),
            );
        }

        added
    }

    #[cfg(test)]
    pub(crate) fn done(&self) -> &[Step] {
        &self.done
    }

    /// For the disk, of the files in CHANGED (paths from the top of DIR's repo) only.
    pub(super) fn keep(self, dir: &Path, changed: &[String]) -> Vec<Kept> {
        if self.done.is_empty() {
            return Vec::new();
        }

        let prefix = git(dir, &["rev-parse", "--show-prefix"], None).unwrap_or_default();
        let blob = |content: &Content| match content {
            None => Some(None),
            Some(bytes) => {
                let id = crate::infra::git::run(dir, &["hash-object", "-w", "--stdin"], None, Some(bytes)).ok()?;

                Some(Some(id.trim().to_string()))
            }
        };

        self.done
            .iter()
            .filter_map(|step| {
                let path = format!("{}{}", prefix.trim_end_matches('\n'), step.file.to_str()?);

                changed.contains(&path).then_some(Kept {
                    before: blob(&step.before)?,
                    after: blob(&step.after)?,
                    path,
                })
            })
            .collect()
    }
}

/// FILE from DIR and its content; None: outside of it, or no regular file.
fn read(dir: &Path, file: &Path) -> Option<(PathBuf, Content)> {
    let name = file.strip_prefix(dir).ok()?;
    let content = read_regular(dir, name.to_str()?);
    let known = content.is_some() || file.symlink_metadata().is_err();

    known.then(|| (name.to_path_buf(), content))
}
