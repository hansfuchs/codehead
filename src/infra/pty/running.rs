//! The command a shell runs now: the group of processes that has the terminal, and its name.

use std::fs::File;
use std::os::fd::AsRawFd;

/// Programs that run a script: with one named by its full path (a `#!` line), the script is the command.
const INTERPRETERS: [&str; 8] = ["node", "bun", "python", "python3", "ruby", "perl", "sh", "bash"];

/// The leader of the group that has MASTER's terminal.
pub(super) fn front(master: &File) -> Option<u32> {
    // SAFETY: tcgetpgrp(3) reads the group of an open descriptor; 0 memory is touched
    let group = unsafe { libc::tcgetpgrp(master.as_raw_fd()) };

    u32::try_from(group).ok().filter(|group| *group > 0)
}

/// SIGKILL to GROUP, only while it is in SESSION: a number the system gave away again is not.
pub(super) fn kill_front(group: u32, session: u32) {
    let (Ok(leader), Ok(session)) = (libc::pid_t::try_from(group), libc::pid_t::try_from(session)) else {
        return;
    };

    // SAFETY: getsid(2) only reads a process's session; 0 memory is touched
    if unsafe { libc::getsid(leader) } == session {
        crate::infra::process::kill_group(group);
    }
}

/// What the owner would call process PID: `cargo watch`, `pnpm dev`; None: it is gone.
pub(super) fn name(pid: u32) -> Option<String> {
    let name = tidy(&arguments(pid)?);

    (!name.is_empty()).then_some(name)
}

#[cfg(target_os = "linux")]
fn arguments(pid: u32) -> Option<Vec<String>> {
    let line = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;

    Some(
        line.split(|byte| *byte == 0)
            .filter(|argument| !argument.is_empty())
            .map(|argument| String::from_utf8_lossy(argument).into_owned())
            .collect(),
    )
}

// shortcut: the program's name without its arguments, read KERN_PROCARGS2 when a Mac user asks for them.
#[cfg(target_os = "macos")]
fn arguments(pid: u32) -> Option<Vec<String>> {
    let mut buffer = [0u8; 256];
    let pid = libc::c_int::try_from(pid).ok()?;

    // SAFETY: the kernel writes at most the buffer's size
    let length = unsafe { libc::proc_name(pid, buffer.as_mut_ptr().cast(), buffer.len() as u32) };
    let length = usize::try_from(length).ok().filter(|length| *length > 0)?;

    Some(vec![String::from_utf8_lossy(&buffer[..length]).into_owned()])
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn arguments(_pid: u32) -> Option<Vec<String>> {
    None
}

/// ARGUMENTS as the owner typed them: 0 folder before the program, 0 interpreter before a script, 0 control characters.
fn tidy(arguments: &[String]) -> String {
    let base = |path: &str| {
        path.rsplit('/')
            .next()
            .unwrap_or(path)
            .trim_start_matches('-')
            .to_string()
    };

    let script = arguments.len() > 1 && INTERPRETERS.contains(&base(&arguments[0]).as_str());
    let from = usize::from(script && arguments[1].starts_with('/'));
    let Some((program, rest)) = arguments.get(from..).and_then(<[String]>::split_first) else {
        return String::new();
    };

    std::iter::once(base(program))
        .chain(rest.iter().cloned())
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .map(|letter| if letter.is_control() { ' ' } else { letter })
        .take(80)
        .collect()
}

/// The shell of this user's account.
pub(crate) fn account_shell() -> Option<String> {
    let mut entry = std::mem::MaybeUninit::<libc::passwd>::uninit();
    let mut found = std::ptr::null_mut();
    let mut buffer: Vec<libc::c_char> = vec![0; 4096];

    // SAFETY: getpwuid_r(3) fills ENTRY and at most the buffer's size; FOUND is null unless ENTRY is filled,
    // and its strings live in the buffer, which is still here
    let shell = unsafe {
        libc::getpwuid_r(
            libc::getuid(),
            entry.as_mut_ptr(),
            buffer.as_mut_ptr(),
            buffer.len(),
            &raw mut found,
        );

        if found.is_null() {
            return None;
        }

        std::ffi::CStr::from_ptr((*found).pw_shell)
            .to_string_lossy()
            .into_owned()
    };

    (!shell.is_empty()).then_some(shell)
}

#[cfg(test)]
#[path = "pty_running_tests.rs"]
mod tests;
