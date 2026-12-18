//! A child in a session of its own, started without fork: `posix_spawn` with its setsid flag.
//! `pre_exec(setsid)` makes std fork, and a fork copies the page tables of the whole process
//! while every other thread waits on the memory map: 10 to 30 ms per git call in a codehead
//! with long threads open, on the start path and in every background read.

use std::ffi::{CString, OsStr, OsString};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};

#[cfg(target_vendor = "apple")]
const SETSID: libc::c_short = 0x0400;
#[cfg(not(target_vendor = "apple"))]
const SETSID: libc::c_short = libc::POSIX_SPAWN_SETSID;

/// Where 1 standard stream of the child goes.
pub(crate) enum Stream {
    Null,
    Fd(OwnedFd),
}

/// COMMAND (its program, args, env changes, dir: 0 `env_clear`, 0 `pre_exec`: a sandbox fd comes
/// from `sandbox::inherited`) as the leader of a new session
/// and its process group, STREAMS on its stdin, stdout, stderr. Its pid.
pub(crate) fn spawn(command: &Command, streams: &[Stream; 3]) -> Result<u32, String> {
    let env = environment(command);
    let program = resolve(command.get_program(), &env, command.get_current_dir())?;
    let argv = c_strings(std::iter::once(command.get_program()).chain(command.get_args()))?;
    let envp = c_strings(env.iter().map(|(key, value)| pair(key, value)))?;
    let (argv, envp) = (pointers(&argv), pointers(&envp));
    let program = c_string(program.as_os_str())?;
    let dir = command
        .get_current_dir()
        .map(|dir| c_string(dir.as_os_str()))
        .transpose()?;
    let null = c_string(OsStr::new("/dev/null"))?;

    // a bwrap seccomp filter: Linux only
    #[cfg(target_os = "linux")]
    let inherited = super::sandbox::inherited(command).map_err(|error| error.to_string())?;
    #[cfg(not(target_os = "linux"))]
    let inherited: Vec<(OwnedFd, i32)> = Vec::new();
    let mut pid: libc::pid_t = 0;

    // SAFETY: attr and actions are initialized before use and destroyed after; every pointer
    // (program, argv, envp, dir, null) outlives the call; argv and envp end with a null pointer.
    let code = unsafe {
        let mut attr = std::mem::MaybeUninit::<libc::posix_spawnattr_t>::uninit();
        let mut actions = std::mem::MaybeUninit::<libc::posix_spawn_file_actions_t>::uninit();

        libc::posix_spawnattr_init(attr.as_mut_ptr());
        libc::posix_spawn_file_actions_init(actions.as_mut_ptr());
        session_attributes(attr.as_mut_ptr());
        file_actions(actions.as_mut_ptr(), streams, dir.as_ref(), &null);

        for (fd, target) in &inherited {
            libc::posix_spawn_file_actions_adddup2(actions.as_mut_ptr(), fd.as_raw_fd(), *target);
        }

        let code = libc::posix_spawn(
            &raw mut pid,
            program.as_ptr(),
            actions.as_ptr(),
            attr.as_ptr(),
            argv.as_ptr(),
            envp.as_ptr(),
        );

        libc::posix_spawn_file_actions_destroy(actions.as_mut_ptr());
        libc::posix_spawnattr_destroy(attr.as_mut_ptr());
        code
    };
    if code != 0 {
        return Err(std::io::Error::from_raw_os_error(code).to_string());
    }

    u32::try_from(pid).map_err(|error| error.to_string())
}

/// The end of child PID (a child of `spawn`): its status, once.
pub(crate) fn wait(pid: u32) -> std::io::Result<ExitStatus> {
    reap(pid, 0).map(Option::unwrap_or_default)
}

/// `wait` without the wait: None while PID runs.
pub(crate) fn try_wait(pid: u32) -> std::io::Result<Option<ExitStatus>> {
    reap(pid, libc::WNOHANG)
}

/// Child PID, the leader of its process group, goes on if a signal stopped it. Its end stays for
/// the one who waits for it.
pub(crate) fn continue_stopped(pid: u32) {
    let Ok(group) = libc::pid_t::try_from(pid) else { return };
    let mut info = std::mem::MaybeUninit::<libc::siginfo_t>::zeroed();

    // SAFETY: waitid(2) with WNOWAIT changes 0 state; INFO outlives the call and is valid zeroed
    // (a child that did not stop leaves it so); a reaped child is an error: 0 foreign group.
    unsafe {
        let options = libc::WSTOPPED | libc::WNOHANG | libc::WNOWAIT;
        let seen = libc::waitid(libc::P_PID, pid, info.as_mut_ptr(), options) == 0;

        if seen && info.assume_init().si_signo != 0 {
            libc::killpg(group, libc::SIGCONT);
        }
    }
}

/// Child PID (not yet reaped) reads its config again: `SIGUSR1`, as Helix takes it.
pub(crate) fn reload(pid: u32) {
    let Ok(pid) = libc::pid_t::try_from(pid) else { return };

    // SAFETY: waitid(2) with WNOWAIT changes 0 state; it fails for a pid that is 0 child of this
    // process (any more), so kill(2) hits 0 foreign process.
    unsafe {
        let mut info = std::mem::MaybeUninit::<libc::siginfo_t>::zeroed();
        let options = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;

        if libc::waitid(libc::P_PID, pid as libc::id_t, info.as_mut_ptr(), options) == 0 {
            libc::kill(pid, libc::SIGUSR1);
        }
    }
}

fn reap(pid: u32, options: libc::c_int) -> std::io::Result<Option<ExitStatus>> {
    let pid = libc::pid_t::try_from(pid).map_err(std::io::Error::other)?;
    let mut status = 0;

    loop {
        // SAFETY: waitpid(2) on this process's own child; STATUS outlives the call.
        match unsafe { libc::waitpid(pid, &raw mut status, options) } {
            0 => return Ok(None),
            -1 => {}
            _ => return Ok(Some(ExitStatus::from_raw(status))),
        }

        let error = std::io::Error::last_os_error();
        if error.kind() != std::io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

/// A new session (0 terminal), SIGPIPE back to its default (this process ignores it, an exec
/// keeps an ignored signal ignored), 0 blocked signal.
///
/// SAFETY: ATTR is an initialized spawn attribute set.
unsafe fn session_attributes(attr: *mut libc::posix_spawnattr_t) {
    // SAFETY: the sets live on this stack up to the calls that copy them into ATTR.
    unsafe {
        let mut defaults = std::mem::MaybeUninit::<libc::sigset_t>::uninit();
        let mut mask = std::mem::MaybeUninit::<libc::sigset_t>::uninit();

        libc::sigemptyset(defaults.as_mut_ptr());
        libc::sigaddset(defaults.as_mut_ptr(), libc::SIGPIPE);
        libc::sigemptyset(mask.as_mut_ptr());
        libc::posix_spawnattr_setsigdefault(attr, defaults.as_ptr());
        libc::posix_spawnattr_setsigmask(attr, mask.as_ptr());
        let flags =
            SETSID | libc::POSIX_SPAWN_SETSIGDEF as libc::c_short | libc::POSIX_SPAWN_SETSIGMASK as libc::c_short;

        libc::posix_spawnattr_setflags(attr, flags);
    }
}

/// The child's dir and its standard streams.
///
/// SAFETY: ACTIONS is an initialized file action list; DIR and NULL outlive the spawn.
unsafe fn file_actions(
    actions: *mut libc::posix_spawn_file_actions_t,
    streams: &[Stream; 3],
    dir: Option<&CString>,
    null: &CString,
) {
    // SAFETY: the list copies the paths it needs; the fds stay open up to the spawn.
    unsafe {
        if let Some(dir) = dir {
            libc::posix_spawn_file_actions_addchdir_np(actions, dir.as_ptr());
        }

        for (target, stream) in (0..).zip(streams) {
            match stream {
                Stream::Null => libc::posix_spawn_file_actions_addopen(actions, target, null.as_ptr(), libc::O_RDWR, 0),
                Stream::Fd(fd) => libc::posix_spawn_file_actions_adddup2(actions, fd.as_raw_fd(), target),
            };
        }
    }
}

/// This process's environment with COMMAND's changes.
fn environment(command: &Command) -> Vec<(OsString, OsString)> {
    let mut env: Vec<(OsString, OsString)> = std::env::vars_os().collect();

    for (key, value) in command.get_envs() {
        env.retain(|(name, _)| name != key);

        if let Some(value) = value {
            env.push((key.to_os_string(), value.to_os_string()));
        }
    }

    env
}

/// PROGRAM as a path: as given with a `/` in it (relative: to DIR, as the child sees it), else
/// the 1st executable file of that name on the child's PATH.
fn resolve(program: &OsStr, env: &[(OsString, OsString)], dir: Option<&Path>) -> Result<PathBuf, String> {
    if program.as_bytes().contains(&b'/') {
        return Ok(PathBuf::from(program));
    }

    let path = env
        .iter()
        .find(|(key, _)| key == "PATH")
        .map(|(_, value)| value.clone());
    let base = dir.map(Path::to_path_buf);

    std::env::split_paths(&path.unwrap_or_default())
        .map(|entry| match &base {
            Some(base) if entry.is_relative() => base.join(entry).join(program),
            _ => entry.join(program),
        })
        .find(|candidate| executable(candidate))
        .ok_or_else(|| {
            format!(
                "{}: {}",
                program.to_string_lossy(),
                std::io::Error::from_raw_os_error(libc::ENOENT)
            )
        })
}

fn executable(candidate: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;

    std::fs::metadata(candidate).is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

fn pair(key: &OsStr, value: &OsStr) -> OsString {
    let mut joined = key.to_os_string();

    joined.push("=");
    joined.push(value);
    joined
}

fn c_string(text: &OsStr) -> Result<CString, String> {
    CString::new(text.as_bytes()).map_err(|error| error.to_string())
}

fn c_strings(texts: impl Iterator<Item = impl AsRef<OsStr>>) -> Result<Vec<CString>, String> {
    texts.map(|text| c_string(text.as_ref())).collect()
}

/// TEXTS as the null-ended pointer list exec takes.
fn pointers(texts: &[CString]) -> Vec<*mut libc::c_char> {
    texts
        .iter()
        .map(|text| text.as_ptr().cast_mut())
        .chain(std::iter::once(std::ptr::null_mut()))
        .collect()
}

#[cfg(test)]
#[path = "spawn_tests.rs"]
mod tests;
