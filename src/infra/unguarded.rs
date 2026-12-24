//! Folders an agent got with 0 repo in them: a `.git` that shows up later is the agent's, its config names programs.
//!
//! The sandbox binds a repo's config read only, but a missing file has 0 bind. So the process that runs the agent
//! marks the folder, and codehead's own git stays out of it until that process ended and the config is harmless.

use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

/// The markers this process holds: each file stays locked until the process ends.
static HELD: Mutex<Option<HashMap<PathBuf, File>>> = Mutex::new(None);

/// Config keys that name 0 program and 0 other file, next to `repo_config::safe_key`. `*`: any name.
const HARMLESS: [&str; 17] = [
    "core.repositoryformatversion",
    "core.filemode",
    "core.bare",
    "core.logallrefupdates",
    "core.ignorecase",
    "core.precomposeunicode",
    "core.symlinks",
    "core.sparsecheckout",
    "core.sparsecheckoutcone",
    "index.sparse",
    "init.defaultbranch",
    "remote.*.url",
    "remote.*.fetch",
    "remote.*.pushurl",
    "branch.*.remote",
    "branch.*.pushremote",
    "extensions.*",
];

fn markers() -> PathBuf {
    crate::engine::data_dir().join("unguarded")
}

/// CHECKOUT has 0 repo of its own while an agent of this process may write in it.
pub(crate) fn mark(checkout: &Path) -> std::io::Result<()> {
    mark_in(&markers(), checkout)
}

fn mark_in(markers: &Path, checkout: &Path) -> std::io::Result<()> {
    let checkout = checkout.canonicalize()?;
    let mut held = HELD.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let held = held.get_or_insert_default();
    if held.contains_key(&checkout) {
        return Ok(());
    }

    std::fs::create_dir_all(markers)?;

    // locked before it has its name: a look at the folder never finds it free
    let name = format!("{}-{}-{}", std::process::id(), crate::engine::now_ms(), held.len());
    let written = markers.join(format!("{name}.new"));
    let mut file = File::create(&written)?;

    std::io::Write::write_all(&mut file, checkout.as_os_str().as_encoded_bytes())?;
    crate::infra::pushlock::try_lock(&file);
    std::fs::rename(&written, markers.join(name))?;
    held.insert(checkout, file);

    Ok(())
}

/// codehead's git (and gh, which runs git) may start in DIR. Err: why not.
pub(crate) fn check(dir: &Path) -> Result<(), String> {
    check_in(&markers(), dir)
}

fn check_in(markers: &Path, dir: &Path) -> Result<(), String> {
    let Ok(entries) = std::fs::read_dir(markers) else {
        return Ok(());
    };

    let entries: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    let Some(dir) = dir.canonicalize().ok().filter(|_| !entries.is_empty()) else {
        return Ok(());
    };

    // shortcut: a repo the agent makes in a subfolder passes, mark those too once codehead runs git there by itself
    let top = dir.ancestors().find(|folder| is_repo(folder));
    let applies = |marked: &Path| top.map_or_else(|| dir.starts_with(marked), |top| top == marked);
    let found: Vec<PathBuf> = entries
        .into_iter()
        .filter(|marker| marked_folder(marker).is_some_and(|marked| applies(&marked)))
        .collect();
    if found.iter().any(|marker| running(marker)) {
        return Err(format!(
            "{}: this folder had no git repo when its agent started: codehead runs no git here until that agent's host restarts",
            top.unwrap_or(&dir).display()
        ));
    }

    let Some((top, marker)) = top.zip(found.first()) else {
        return Ok(());
    };

    harmless(top).map_err(|why| {
        format!(
            "{}: an agent made this repo, and {why}: codehead runs no git here. Remove it, or delete {} when it is yours",
            top.display(),
            marker.display()
        )
    })?;

    for marker in &found {
        let _ = std::fs::remove_file(marker);
    }

    Ok(())
}

/// The folder MARKER names. None: gone, or still being written.
fn marked_folder(marker: &Path) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;

    if marker.extension().is_some() {
        return None;
    }

    // host file: codehead's data dir, 0 agent writes there
    let bytes = std::fs::read(marker).ok()?;

    Some(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
}

/// The process that made MARKER lives: it holds the lock (a pid could be another program's by now).
fn running(marker: &Path) -> bool {
    File::open(marker).is_ok_and(|file| !crate::infra::pushlock::try_lock(&file))
}

/// git takes FOLDER as a repo's top: a `.git` of any kind, or a bare repo.
fn is_repo(folder: &Path) -> bool {
    folder.join(".git").symlink_metadata().is_ok()
        || (folder.join("HEAD").exists() && folder.join("objects").exists() && folder.join("refs").exists())
}

/// 0 file of the repo TOP starts a program or leads git elsewhere. Err: what does.
fn harmless(top: &Path) -> Result<(), String> {
    let git = top.join(".git");
    if !git.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
        return Err("its .git is no plain folder".into());
    }

    // host file: read only once the agent's process ended
    let text = |name: &str| std::fs::read_to_string(git.join(name)).unwrap_or_default();

    if !matches!(text("commondir").trim(), "" | ".") {
        return Err("its .git/commondir names another repo".into());
    }

    if !text("objects/info/alternates").trim().is_empty() {
        return Err("its .git/objects/info/alternates names other objects".into());
    }

    if git.join("modules").exists() {
        return Err("it has submodules in .git/modules".into());
    }

    let hook = std::fs::read_dir(git.join("hooks"))
        .into_iter()
        .flatten()
        .flatten()
        .find(|entry| entry.path().extension().is_none_or(|extension| extension != "sample"));
    if let Some(hook) = hook {
        return Err(format!("it has the hook {}", hook.path().display()));
    }

    for name in ["config", "config.worktree"] {
        let file = git.join(name);
        if file.symlink_metadata().is_ok()
            && let Some(key) = keys(&file)?.into_iter().find(|key| !harmless_key(key))
        {
            return Err(format!("its .git/{name} sets {key}"));
        }
    }

    Ok(())
}

/// The keys the config FILE sets. `--file` follows 0 include and reads 0 other config.
fn keys(file: &Path) -> Result<Vec<String>, String> {
    let wait = std::time::Duration::from_secs(5);
    let mut command = Command::new(crate::infra::pushlock::git_bin());

    command
        .args(["config", "--list", "--name-only", "-z", "--file"])
        .arg(file)
        .current_dir("/");

    let out = crate::infra::process::run(command, None, wait)
        .and_then(|finished| finished.text("git", wait))
        .map_err(|error| format!("its config is unreadable ({error})"))?;

    Ok(out
        .split('\0')
        .filter(|key| !key.is_empty())
        .map(str::to_string)
        .collect())
}

fn harmless_key(key: &str) -> bool {
    let key = key.to_lowercase();

    crate::engine::repo_config::safe_key(&key)
        || HARMLESS.iter().any(|safe| match safe.split_once('*') {
            Some((start, end)) => key.len() > start.len() + end.len() && key.starts_with(start) && key.ends_with(end),
            None => key == *safe,
        })
}

#[cfg(test)]
#[path = "unguarded_tests.rs"]
mod tests;
