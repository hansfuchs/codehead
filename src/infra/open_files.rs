//! The open-file limit of the process. launchd starts GUI apps, and so the shells of their
//! terminals, with a soft limit of 256. `FSEvents` takes about 10 fds per watched root: over
//! that `FSEventStreamCreate` fails and closes fd 0, the tty, and the screen ends with
//! `no terminal` (before that: a double free in notify, a bus error).

/// macOS `OPEN_MAX`: the soft limit `setrlimit` takes where it refuses a higher one.
const OPEN_MAX: libc::rlim_t = 10240;

/// The soft `RLIMIT_NOFILE` up to the hard limit, capped at the kernel's per-process maximum.
/// Children (harnesses, git) inherit it.
pub(crate) fn raise_limit() {
    let Some(mut limit) = current() else {
        return;
    };

    let target = wanted(limit.rlim_max, max_per_process());

    if target <= limit.rlim_cur {
        return;
    }

    for soft in [target, target.min(OPEN_MAX)] {
        limit.rlim_cur = soft;

        // SAFETY: LIMIT is a live rlimit; setrlimit only reads it.
        if unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &raw const limit) } == 0 {
            return;
        }
    }
}

/// The soft and hard `RLIMIT_NOFILE`. None: getrlimit failed.
pub(crate) fn current() -> Option<libc::rlimit> {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };

    // SAFETY: LIMIT is a live rlimit getrlimit writes.
    (unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &raw mut limit) } == 0).then_some(limit)
}

/// The soft limit to ask for: HARD (often `RLIM_INFINITY`), capped at KERNEL when known.
fn wanted(hard: libc::rlim_t, kernel: Option<libc::rlim_t>) -> libc::rlim_t {
    kernel.map_or(hard, |kernel| hard.min(kernel))
}

#[cfg(target_os = "macos")]
fn max_per_process() -> Option<libc::rlim_t> {
    let mut max: libc::c_int = 0;
    let mut size = std::mem::size_of::<libc::c_int>();

    // SAFETY: a NUL-terminated name; MAX and SIZE are live and SIZE holds MAX's size.
    let read = unsafe {
        libc::sysctlbyname(
            c"kern.maxfilesperproc".as_ptr(),
            (&raw mut max).cast(),
            &raw mut size,
            std::ptr::null_mut(),
            0,
        )
    };

    (read == 0 && max > 0).then(|| libc::rlim_t::try_from(max).unwrap_or(OPEN_MAX))
}

/// Linux: the hard limit is finite (`fs.nr_open`), 0 cap needed.
#[cfg(not(target_os = "macos"))]
fn max_per_process() -> Option<libc::rlim_t> {
    None
}

#[cfg(test)]
#[path = "open_files_tests.rs"]
mod tests;
