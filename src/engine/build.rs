//! The builds of codehead that agents run. Each build has its own dir `<data>/bin/<id>/`
//! (`codehead`, `git` and `gh` → `codehead`), written once and never changed. A host pins the
//! build it started with: its MCP servers, git and gh shims and proxy bridge come from that
//! dir, so a rebuild never changes a file under a running process and 0 process tree mixes 2
//! builds. The data dir is never hidden by a sandbox (a build dir in a repo can be). A host on
//! an older build ends once idle (`outdated`): the next message starts it on the newest. A
//! build dir goes once 0 live host runs it (`sweep`).

use std::path::{Path, PathBuf};

use super::{data_dir, exe};

/// 1 build: its id (the binary file's size, mtime, inode), its dir.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Build {
    pub id: String,
    pub dir: PathBuf,
}

impl Build {
    /// The build's codehead binary.
    pub(crate) fn exe(&self) -> PathBuf {
        self.dir.join("codehead")
    }
}

/// The dir of every build.
pub(crate) fn root() -> PathBuf {
    data_dir().join("bin")
}

/// The id of the binary at BIN: a new build is a new file (size, mtime, inode).
pub(crate) fn id_of(bin: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt;

    let meta = std::fs::metadata(bin).ok()?;

    Some(format!(
        "{}-{}{:09}-{}",
        meta.len(),
        meta.mtime(),
        meta.mtime_nsec(),
        meta.ino()
    ))
}

/// The build of the running binary, its dir made when missing. None: 0 copy possible (the
/// caller runs `exe` itself); tests: always (0 copy of the test binary per spawn).
pub(crate) fn current() -> Option<Build> {
    if cfg!(test) {
        return None;
    }

    let exe = exe();
    let root = root();

    // a process of a build dir (an agent's MCP server, a shim): that build
    if let Some(dir) = exe.parent().filter(|dir| dir.parent() == Some(root.as_path())) {
        let id = dir.file_name()?.to_string_lossy().into_owned();

        return Some(Build {
            id,
            dir: dir.to_path_buf(),
        });
    }

    let id = id_of(&exe)?;
    let build = Build {
        dir: root.join(&id),
        id,
    };

    if !build.exe().is_file() {
        stage(&exe, &build).ok()?;
    }

    Some(build)
}

/// The binary agents run: the current build's, else codehead's own.
pub(crate) fn agent_exe() -> PathBuf {
    current().map_or_else(exe, |build| build.exe())
}

/// A newer build than ID is on disk: the binary at codehead's path changed since.
pub(crate) fn outdated(id: &str) -> bool {
    id_of(&exe()).is_some_and(|now| now != id)
}

/// BUILD's dir from EXE: made beside it, then renamed into place (0 half dir is ever seen).
fn stage(exe: &Path, build: &Build) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let parent = build.dir.parent().unwrap_or(&build.dir);
    let partial = parent.join(format!(".{}-{}", build.id, std::process::id()));
    let _ = std::fs::remove_dir_all(&partial);

    std::fs::create_dir_all(&partial)?;
    std::fs::copy(exe, partial.join("codehead"))?;
    std::fs::set_permissions(partial.join("codehead"), std::fs::Permissions::from_mode(0o755))?;

    for shim in ["git", "gh"]
        .into_iter()
        .chain(installed(&crate::infra::stand_in::PROGRAMS))
    {
        std::os::unix::fs::symlink("codehead", partial.join(shim))?;
    }

    // another process staged the same build first: its dir stays
    if std::fs::rename(&partial, &build.dir).is_err() {
        let _ = std::fs::remove_dir_all(&partial);
    }

    build
        .exe()
        .is_file()
        .then_some(())
        .ok_or_else(|| std::io::Error::other("0 build dir"))
}

/// The PROGRAMS on PATH: a stand-in for a missing one would make `command -v` lie.
/// shortcut: PATH at staging, once per build; a program installed later gets its stand-in with the next build.
fn installed<'a>(programs: &[&'a str]) -> Vec<&'a str> {
    programs
        .iter()
        .copied()
        .filter(|name| crate::infra::pushlock::real_bin(name).is_some())
        .collect()
}

/// A build dir this young is never swept.
const SWEEP_GRACE: std::time::Duration = std::time::Duration::from_mins(2);

/// The build dirs (and older codehead's copies) but the ones of KEEP go.
pub(crate) fn sweep(keep: &[String]) {
    sweep_in(&root(), keep);
}

fn sweep_in(root: &Path, keep: &[String]) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };

    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let staging = name.starts_with('.');
        let path = entry.path();

        // a host that just started writes its marker a moment after its bind: a young build
        // stays this round
        let young = std::fs::metadata(&path)
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|at| at.elapsed().ok())
            .is_some_and(|age| age < SWEEP_GRACE);
        if staging || young || keep.contains(&name) {
            continue;
        }

        let _ = if path.is_dir() {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
    }
}

/// The builds live hosts run (`<run>/<thread>.build`), + the current one: the ones to keep.
pub(crate) fn in_use() -> Vec<String> {
    let mut ids: Vec<String> = current().map(|build| build.id).into_iter().collect();

    let Ok(entries) = std::fs::read_dir(super::run_dir()) else {
        return ids;
    };

    for path in entries.flatten().map(|entry| entry.path()) {
        let Some(thread) = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_suffix(".build"))
        else {
            continue;
        };

        if super::client::alive(thread)
            && let Ok(id) = std::fs::read_to_string(&path)
        {
            ids.push(id.trim().to_string());
        }
    }

    ids
}

/// The file that says which build the host of THREAD runs.
pub(crate) fn marker(thread: &str) -> PathBuf {
    super::run_dir().join(format!("{thread}.build"))
}

#[cfg(test)]
#[path = "build_tests.rs"]
mod tests;
