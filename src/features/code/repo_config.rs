//! A repo's own Helix config (`.helix/`): its language servers, formatters and key bindings run
//! as the owner as soon as a file opens, and Helix never asks. An agent or a pulled branch can
//! write it, so codehead asks before Helix starts on one it has not seen.

use std::io::Write;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::editors::{Editor, HELIX};

const FILES: [&str; 2] = [".helix/config.toml", ".helix/languages.toml"];

/// An editor that waits for the owner's yes to the repo's config.
pub(crate) struct Blocked {
    pub editor: Editor,
    /// The files it would read.
    files: String,
    /// Their content as asked about: a later change asks again.
    digest: String,
}

impl Blocked {
    /// What the tab shows; KEY allows it.
    pub(crate) fn line(&self, key: &str) -> String {
        format!(
            "{}: new or changed, can run commands as you · {key}: allow + start {}",
            self.files, self.editor.name
        )
    }

    /// The owner's yes, kept for this repo and content; Err: why it was not.
    pub(crate) fn allow(&self) -> Result<(), String> {
        let path = allowed_path();

        std::fs::create_dir_all(crate::engine::data_dir())
            .and_then(|()| std::fs::OpenOptions::new().create(true).append(true).open(&path))
            // 1 write: 2 yeses at once never share a line
            .and_then(|mut file| file.write_all(format!("{}\n", self.digest).as_bytes()))
            .map_err(|error| format!("{}: {error}", path.display()))
    }
}

/// 1 digest per line. In the data dir: agents cannot write there.
fn allowed_path() -> PathBuf {
    crate::engine::data_dir().join("helix-allowed")
}

/// EDITOR on checkout DIR, with the owner's yes to the repo's config (0 config: 0 question).
// shortcut: the 2 files only. A script they name can change later, so can they between this look
// and Helix's own; a wrapper with another name is not seen as Helix. Upgrade: Helix's own
// workspace trust, once released.
pub(super) fn check(dir: &Path, editor: Editor) -> Result<Editor, Box<Blocked>> {
    let program = editor.argv.first().and_then(|bin| Path::new(bin).file_name());
    if !program.is_some_and(|name| HELIX.iter().any(|helix| name == *helix)) {
        return Ok(editor);
    }

    let workspace = workspace(dir);

    let found: Vec<(&str, Vec<u8>)> = FILES
        .iter()
        .filter_map(|file| Some((*file, content(&workspace.join(file))?)))
        .collect();
    if found.is_empty() {
        return Ok(editor);
    }

    let digest = digest(workspace, &found);

    let allowed = std::fs::read_to_string(allowed_path()).unwrap_or_default();
    if allowed.lines().any(|line| line == digest) {
        return Ok(editor);
    }

    let files: Vec<&str> = found.iter().map(|(file, _)| *file).collect();

    Err(Box::new(Blocked {
        editor,
        files: files.join(" + "),
        digest,
    }))
}

/// The dir whose `.helix/` Helix reads from DIR: the nearest one up with a repo or a `.helix`.
fn workspace(dir: &Path) -> &Path {
    dir.ancestors()
        .find(|up| {
            [".git", ".svn", ".jj", ".helix"]
                .iter()
                .any(|marker| up.join(marker).exists())
        })
        .unwrap_or(dir)
}

/// What PATH holds, tagged; None: 0 such file. Not a plain file (reading a pipe would hold
/// codehead) or 0 right to read it: its own tag, so it never counts as a text the owner allowed.
fn content(path: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::metadata(path).ok()?;
    let text = meta.is_file().then(|| std::fs::read(path).ok()).flatten();

    Some(text.map_or_else(|| b"unreadable".to_vec(), |text| [b"text:".as_slice(), &text].concat()))
}

/// The config FOUND in WORKSPACE, as 1 line. The repo is part of it (its worktrees share it): a
/// relative command is another program in another repo.
fn digest(workspace: &Path, found: &[(&str, Vec<u8>)]) -> String {
    let repo = crate::domain::threads::common_dir(workspace).unwrap_or_else(|| workspace.to_path_buf());
    let repo = repo.canonicalize().unwrap_or(repo);
    let mut hasher = Sha256::new();

    hasher.update(repo.as_os_str().as_encoded_bytes());

    for (file, content) in found {
        hasher.update(format!("\0{file}\0{}\0", content.len()));
        hasher.update(content);
    }

    format!("{:x}", hasher.finalize())
}

#[cfg(test)]
#[path = "code_repo_config_tests.rs"]
mod tests;
