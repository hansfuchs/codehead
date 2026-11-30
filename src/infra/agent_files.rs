//! Host-side reads and writes of paths an agent can name or shape (its worktree, the base
//! worktree its tests run in). codehead runs outside the sandbox: a symlink the agent planted
//! (`x_test.rs -> ~/.ssh/id_ed25519`, a dir link to `~/.config`) would make codehead read a
//! hidden file for it, or write outside. Regular files only, parents inside the root.

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Component, Path, PathBuf};

/// ROOT joined with the relative path REL, when REL stays inside ROOT by its words (0 `..`, 0
/// absolute part) and every existing parent of it below ROOT is a real dir (0 symlink).
pub(crate) fn inside(root: &Path, rel: &str) -> Option<PathBuf> {
    let rel = Path::new(rel);

    if rel.as_os_str().is_empty() || !rel.components().all(|part| matches!(part, Component::Normal(_))) {
        return None;
    }

    let full = root.join(rel);
    let mut parent = root.to_path_buf();

    for part in rel.parent().into_iter().flat_map(Path::components) {
        parent.push(part);

        match std::fs::symlink_metadata(&parent) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return None,
            Err(_) => break,
        }
    }

    Some(full)
}

/// Max. bytes `read_regular` reads: a link to `/dev/zero` or a huge file never fills memory.
const READ_MAX: u64 = 16 * 1024 * 1024;

/// The bytes of REL in ROOT: a regular file inside ROOT only (a symlink, a FIFO: None), at most
/// `READ_MAX` bytes.
pub(crate) fn read_regular(root: &Path, rel: &str) -> Option<Vec<u8>> {
    read_capped(root, rel, READ_MAX)
}

/// `read_regular` as text (bytes that are no UTF-8: None).
pub(crate) fn read_text(root: &Path, rel: &str) -> Option<String> {
    String::from_utf8(read_regular(root, rel)?).ok()
}

/// `read_regular` with at most MAX bytes (the rest unread).
pub(crate) fn read_capped(root: &Path, rel: &str, max: u64) -> Option<Vec<u8>> {
    let file = open_beneath(root, rel)?;

    // the open took what is there now: a FIFO or a device swapped in after a check reads 0
    if !file.metadata().is_ok_and(|meta| meta.is_file()) {
        return None;
    }

    let mut bytes = Vec::new();

    std::io::Read::read_to_end(&mut std::io::Read::take(file, max), &mut bytes).ok()?;

    Some(bytes)
}

/// Max. bytes `copy_out` copies (a git index of a huge repo: some 100 MB).
const COPY_MAX: u64 = 1024 * 1024 * 1024;

/// REL of ROOT copied to TO, a new file (`create_new`: 0 write through a link planted there),
/// with REL's mtime (git's stat cache keeps working on a copied index). Err: REL is no regular
/// file inside ROOT, larger than `COPY_MAX`, or TO is there already.
pub(crate) fn copy_out(root: &Path, rel: &str, to: &Path) -> Result<(), String> {
    let file = open_beneath(root, rel).ok_or_else(|| format!("{rel}: no regular file in {}", root.display()))?;
    let meta = file.metadata().map_err(|error| format!("{rel}: {error}"))?;

    if !meta.is_file() || meta.len() > COPY_MAX {
        return Err(format!("{rel}: no regular file, or over {COPY_MAX} bytes"));
    }

    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(to)
        .map_err(|error| format!("{}: {error}", to.display()))?;

    std::io::copy(&mut std::io::Read::take(file, COPY_MAX), &mut out).map_err(|error| format!("{rel}: {error}"))?;

    if let Ok(modified) = meta.modified() {
        let _ = out.set_modified(modified);
    }

    Ok(())
}

/// REL opened for reading beneath ROOT, 0 symlink in any part of it: `openat2` with
/// `RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS` (0 race with an agent that swaps a parent), else the
/// parent checks and `O_NOFOLLOW`. `O_NONBLOCK`: a FIFO never hangs the open.
fn open_beneath(root: &Path, rel: &str) -> Option<std::fs::File> {
    let path = inside(root, rel)?;

    #[cfg(target_os = "linux")]
    match openat2_beneath(root, rel, libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CLOEXEC) {
        Beneath::Opened(file) => return Some(file),
        Beneath::Refused => return None,
        Beneath::Unsupported => {}
    }

    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()
}

/// What `openat2_beneath` got from the kernel.
#[cfg(target_os = "linux")]
enum Beneath {
    Opened(std::fs::File),
    /// 0 such file, a symlink on the way, a path outside ROOT.
    Refused,
    /// 0 `openat2` here (old kernel, seccomp): the fallback opens.
    Unsupported,
}

/// REL opened beneath ROOT with FLAGS (`O_PATH` takes only `O_DIRECTORY` and `O_CLOEXEC`).
#[cfg(target_os = "linux")]
fn openat2_beneath(root: &Path, rel: &str, flags: i32) -> Beneath {
    use std::ffi::CString;
    use std::os::fd::FromRawFd;
    use std::os::unix::ffi::OsStrExt;

    let (Ok(root_c), Ok(rel_c)) = (CString::new(root.as_os_str().as_bytes()), CString::new(rel)) else {
        return Beneath::Refused;
    };

    // SAFETY: open(2) of a NUL-terminated path; the fd is checked before use.
    let dir = unsafe { libc::open(root_c.as_ptr(), libc::O_PATH | libc::O_DIRECTORY | libc::O_CLOEXEC) };

    if dir < 0 {
        return Beneath::Refused;
    }

    // SAFETY: open_how is plain data; 0 is a valid value for every field.
    let mut how: libc::open_how = unsafe { std::mem::zeroed() };

    how.flags = u64::try_from(flags).unwrap_or_default();
    how.resolve = libc::RESOLVE_BENEATH | libc::RESOLVE_NO_SYMLINKS;

    // SAFETY: openat2(2) with a valid dir fd, a NUL-terminated path and a sized open_how.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_openat2,
            dir,
            rel_c.as_ptr(),
            &raw const how,
            std::mem::size_of::<libc::open_how>(),
        )
    };

    let error = std::io::Error::last_os_error().raw_os_error();

    // SAFETY: dir is an fd this fn opened.
    unsafe { libc::close(dir) };

    if let Ok(fd) = i32::try_from(fd)
        && fd >= 0
    {
        // SAFETY: fd is a new fd the kernel gave this fn; the File owns it now.
        return Beneath::Opened(unsafe { std::fs::File::from_raw_fd(fd) });
    }

    match error {
        Some(libc::ENOSYS | libc::EPERM) => Beneath::Unsupported,
        _ => Beneath::Refused,
    }
}

/// BYTES into REL of ROOT, its missing dirs made: a symlink in its place goes first, 0 write
/// through one (`O_NOFOLLOW`). Err: REL leaves ROOT.
pub(crate) fn write_inside(root: &Path, rel: &str, bytes: &[u8]) -> Result<(), String> {
    let path = inside(root, rel).ok_or_else(|| format!("{rel}: outside {}", root.display()))?;

    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    }

    // made dirs may race with the agent: check the parents again once they exist
    inside(root, rel).ok_or_else(|| format!("{rel}: outside {}", root.display()))?;

    if std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_symlink()) {
        std::fs::remove_file(&path).map_err(|error| format!("{rel}: {error}"))?;
    }

    open_for_write(root, rel, &path)
        .and_then(|mut file| file.write_all(bytes))
        .map_err(|error| format!("{rel}: {error}"))
}

/// REL of ROOT (at PATH) opened to write, truncated, made when missing, 0 link followed.
/// `O_NONBLOCK`: a FIFO planted at the name with 0 reader fails the open (ENXIO), 0 hang.
fn open_for_write(root: &Path, rel: &str, path: &Path) -> std::io::Result<std::fs::File> {
    #[cfg(target_os = "linux")]
    let beneath = create_beneath(root, rel);

    // `openat2` exists on Linux only: elsewhere the O_NOFOLLOW open below, ROOT and REL unused
    #[cfg(not(target_os = "linux"))]
    let beneath: Option<std::io::Result<std::fs::File>> = {
        let _ = (root, rel);

        None
    };

    let file = match beneath {
        Some(opened) => opened?,
        None => std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)?,
    };

    // a FIFO with a reader of the agent's, a device: the write would block or go elsewhere
    if !file.metadata()?.is_file() {
        return Err(std::io::Error::other("no regular file"));
    }

    Ok(file)
}

/// REL created by name in its parent dir, which `openat2` opened beneath ROOT: a parent the
/// agent swaps for a link after the path checks never carries the write outside. None: 0
/// `openat2` here (the path fallback opens).
#[cfg(target_os = "linux")]
fn create_beneath(root: &Path, rel: &str) -> Option<std::io::Result<std::fs::File>> {
    use std::ffi::CString;
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::ffi::OsStrExt;

    let refused = || Some(Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied)));
    let rel_path = Path::new(rel);
    let parent = rel_path
        .parent()
        .and_then(Path::to_str)
        .filter(|dir| !dir.is_empty())
        .unwrap_or(".");

    let Some(name) = rel_path.file_name().and_then(|name| CString::new(name.as_bytes()).ok()) else {
        return refused();
    };

    let dir = match openat2_beneath(root, parent, libc::O_PATH | libc::O_DIRECTORY | libc::O_CLOEXEC) {
        Beneath::Opened(dir) => dir,
        Beneath::Refused => return refused(),
        Beneath::Unsupported => return None,
    };

    let flags = libc::O_WRONLY | libc::O_CREAT | libc::O_TRUNC | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC;

    // SAFETY: openat(2) with a dir fd this fn holds and a NUL-terminated name.
    let fd = unsafe { libc::openat(dir.as_raw_fd(), name.as_ptr(), flags, 0o666 as libc::c_uint) };

    if fd < 0 {
        return Some(Err(std::io::Error::last_os_error()));
    }

    // SAFETY: fd is a new fd the kernel gave this fn; the File owns it now.
    Some(Ok(unsafe { std::fs::File::from_raw_fd(fd) }))
}

/// REL of ROOT removed (a symlink: the link itself). Err: REL leaves ROOT.
pub(crate) fn remove_inside(root: &Path, rel: &str) -> Result<(), String> {
    let path = inside(root, rel).ok_or_else(|| format!("{rel}: outside {}", root.display()))?;

    match std::fs::remove_file(&path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(format!("{rel}: {error}")),
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "agent_files_tests.rs"]
mod tests;
