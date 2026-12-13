//! 1 push per checkout at a time: an flock(2) on a file in the checkout's git dir
//! (`<git-dir>/codehead-push.lock`, a worktree has its own) while a push runs. Every push of a
//! thread takes it: the changes panel's steps, shell mode, the agents. The agents and shell
//! mode run `git` through codehead's shim (`<data dir>/shim/git` → the codehead binary, first on
//! their PATH): a push waits for the lock, any other git command runs as is. A held lock: the
//! push stops with a message; the changes panel shows its commits as PUSHING.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The lock's file name in the git dir.
const FILE: &str = "codehead-push.lock";

/// Who holds the lock: process, its name (an agent, `you`, `shell`), since when (ms).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Holder {
    pub pid: u32,
    pub by: String,
    pub at: u64,
}

/// The lock while it lives: an flock(2) on the file, held by its open file (a crash, a kill
/// frees it: 0 stale lock). Dropped: its text goes, the file stays (a removed file would let a
/// 2nd process lock a new one while a 3rd still holds the old). None: 0 file (a git dir 0 one
/// can write in, e.g. an agent's sandbox): the push runs unguarded rather than never.
#[derive(Debug)]
pub(crate) struct Guard(Option<std::fs::File>);

impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(file) = &self.0 {
            let _ = file.set_len(0);
        }
    }
}

/// FILE locked now (0 wait). False: another process holds it.
fn try_lock(file: &std::fs::File) -> bool {
    use std::os::fd::AsRawFd;

    // SAFETY: flock(2) on an fd FILE owns; the lock ends when FILE closes.
    unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) == 0 }
}

/// The holder FILE names (its text; empty: it is being written, `?`).
fn holder_of(file: &mut std::fs::File) -> Holder {
    use std::io::{Read, Seek};

    let mut text = String::new();
    let _ = file.rewind().and_then(|()| file.read_to_string(&mut text));

    serde_json::from_str(&text).unwrap_or_else(|_| Holder {
        pid: 0,
        by: "?".into(),
        at: 0,
    })
}

/// The git dir of the checkout DIR (a worktree: its own), GLOBALS the git options before the
/// subcommand (`-C x`). None: 0 git repo.
pub(crate) fn git_dir(dir: &Path, globals: &[OsString]) -> Option<PathBuf> {
    let out = Command::new(real_git()?)
        .current_dir(dir)
        .args(globals)
        .args(["rev-parse", "--absolute-git-dir"])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let trimmed = text.trim();

    (out.status.success() && !trimmed.is_empty()).then(|| PathBuf::from(trimmed))
}

/// The holder of the lock in `GIT_DIR`. None: free (its holder ended, crashed or never was).
pub(crate) fn held_in(git_dir: &Path) -> Option<Holder> {
    let mut file = std::fs::OpenOptions::new().read(true).open(git_dir.join(FILE)).ok()?;
    if try_lock(&file) {
        // free: the lock this look took ends with FILE
        return None;
    }

    Some(holder_of(&mut file))
}

/// The lock in `GIT_DIR` for BY (process PID). Err: its holder.
pub(crate) fn acquire_in(git_dir: &Path, by: &str, pid: u32) -> Result<Guard, Holder> {
    use std::io::Write;

    let opened = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(git_dir.join(FILE));
    let Ok(mut file) = opened else {
        return Ok(Guard(None));
    };

    // a look at the lock (`held_in`) holds it for a moment: 3 tries over 30 ms before "held"
    let mut locked = try_lock(&file);

    for _ in 0..3 {
        if locked {
            break;
        }

        std::thread::sleep(std::time::Duration::from_millis(10));
        locked = try_lock(&file);
    }

    if !locked {
        return Err(holder_of(&mut file));
    }

    let holder = Holder {
        pid,
        by: by.to_string(),
        at: crate::engine::now_ms(),
    };

    let _ = file.set_len(0);
    let _ = file.write_all(serde_json::to_string(&holder).unwrap_or_default().as_bytes());

    Ok(Guard(Some(file)))
}

/// The toast / message when HOLDER holds the lock.
pub(crate) fn busy_text(holder: &Holder) -> String {
    format!("a push of this thread runs ({}): wait for it to end", holder.by)
}

/// DIR holds codehead's shims: a build dir (`engine::build`), or the 1 shim dir of older
/// codehead versions.
fn shim_like(dir: &Path) -> bool {
    dir.parent() == Some(crate::engine::build::root().as_path()) || dir == crate::engine::data_dir().join("shim")
}

/// PATH with SHIMS first (a build dir: its `git` and `gh` are codehead), 0 other shim dir.
pub(crate) fn path_with_shims(shims: &Path) -> OsString {
    let rest: Vec<PathBuf> = std::env::var_os("PATH").map_or_default(|paths| {
        std::env::split_paths(&paths)
            .filter(|entry| !shim_like(entry))
            .collect()
    });

    std::env::join_paths(std::iter::once(shims.to_path_buf()).chain(rest)).unwrap_or_default()
}

/// The real git: the 1st `git` on PATH that is no codehead shim.
pub(crate) fn real_git() -> Option<PathBuf> {
    real_bin("git")
}

/// The git binary codehead's own git calls run: the real one, never the shim. A push holds the
/// push lock, the shim waits for that lock: through the shim (codehead started from an agent's
/// shell, the shim first on its PATH) the push would stop itself.
pub(crate) fn git_bin() -> PathBuf {
    static BIN: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

    BIN.get_or_init(|| real_git().map_or_else(|| PathBuf::from("git"), |git| direct(&git)))
        .clone()
}

/// The git binary that GIT runs: macOS's `/usr/bin/git` is an xcrun trampoline (10 ms per call
/// more; the changes and landed reads run 10 and more per refresh). Its `--exec-path` holds the
/// real one. GIT itself when that fails.
fn direct(git: &Path) -> PathBuf {
    let wait = std::time::Duration::from_secs(5);
    let mut command = Command::new(git);

    command.arg("--exec-path");

    crate::infra::process::run(command, None, wait)
        .and_then(|finished| finished.text("git", wait))
        .ok()
        .map(|exec| Path::new(exec.trim()).join("git"))
        .and_then(|inner| inner.canonicalize().ok())
        .filter(|inner| std::fs::metadata(inner).is_ok_and(|meta| meta.is_file()))
        .unwrap_or_else(|| git.to_path_buf())
}

/// The 1st BIN on PATH that is no codehead shim (this one's or another codehead's).
pub(crate) fn real_bin(bin: &str) -> Option<PathBuf> {
    let me = std::env::current_exe().ok().and_then(|exe| exe.canonicalize().ok());
    let path = std::env::var_os("PATH")?;

    std::env::split_paths(&path)
        .filter(|dir| !shim_like(dir))
        .map(|dir| dir.join(bin))
        .find(|candidate| {
            let resolved = candidate.canonicalize().ok();

            // another codehead's shim (an agent's PATH holds the owner's): no real BIN either
            let shim_of_codehead = resolved
                .as_deref()
                .and_then(Path::file_name)
                .and_then(|name| name.to_str())
                .is_some_and(|name| name == "codehead" || name.starts_with("codehead-"));

            resolved.is_some()
                && resolved != me
                && !shim_of_codehead
                && std::fs::metadata(candidate).is_ok_and(|meta| {
                    use std::os::unix::fs::PermissionsExt;
                    meta.is_file() && meta.permissions().mode() & 0o111 != 0
                })
        })
}

/// The git options before the subcommand, and the subcommand (None: 0 subcommand).
pub(crate) fn split_args(args: &[OsString]) -> (Vec<OsString>, Option<String>) {
    let mut globals = Vec::new();
    let mut it = args.iter();

    while let Some(arg) = it.next() {
        let text = arg.to_string_lossy();
        if !text.starts_with('-') {
            return (globals, Some(text.into_owned()));
        }

        globals.push(arg.clone());

        // an option with its value in the next arg
        if matches!(
            text.as_ref(),
            "-C" | "-c" | "--git-dir" | "--work-tree" | "--namespace" | "--config-env" | "--exec-path"
        ) && let Some(value) = it.next()
        {
            globals.push(value.clone());
        }
    }

    (globals, None)
}

/// The binary runs as `git` (the shim): a push takes the lock first, any other command runs
/// as is. Never returns.
pub(crate) fn shim_main() -> ! {
    use std::os::unix::process::CommandExt;
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();

    let Some(git) = real_git() else {
        eprintln!("codehead git shim: 0 git on PATH");
        std::process::exit(127);
    };

    let (globals, sub) = split_args(&args);

    // in the sandbox: the calls that need the owner's keys run in the host, a config read here
    if crate::infra::shim_forward::forwarded("git", sub.as_deref())
        && !crate::infra::shim_reads::local_read(&args[globals.len()..])
    {
        crate::infra::shim_forward::git_call(&git, &args, &globals);
    }

    // a write of what the sandbox keeps read only (`packed-refs`, `.git/config`)
    if crate::infra::shim_forward::sandboxed() && crate::infra::shim_writes::host_write(&args[globals.len()..]) {
        crate::infra::shim_forward::git_call(&git, &args, &globals);
    }

    crate::infra::shim_forward::lefthook_call(&args, &globals, sub.as_deref());

    if crate::infra::shim_forward::sandboxed() && matches!(sub.as_deref(), Some("checkout" | "switch")) {
        std::process::exit(crate::infra::branch_pin::held(&git, &args, &globals));
    }

    if sub.as_deref() != Some("push") {
        let error = Command::new(&git).args(&args).exec();

        eprintln!("codehead git shim: {error}");
        std::process::exit(126);
    }

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let by = std::env::var("CODEHEAD_AGENT")
        .ok()
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "shell".into());

    let guard = match git_dir(&cwd, &globals) {
        Some(dir) => match acquire_in(&dir, &by, std::process::id()) {
            Ok(guard) => Some(guard),
            Err(holder) => {
                eprintln!("codehead: {}. The push did not run.", busy_text(&holder));
                std::process::exit(1);
            }
        },
        // 0 repo here: git says so itself
        None => None,
    };

    let code = Command::new(&git)
        .args(&args)
        .status()
        .map_or(127, |status| status.code().unwrap_or(1));

    drop(guard);
    std::process::exit(code);
}

#[cfg(test)]
#[path = "pushlock_tests.rs"]
mod tests;
