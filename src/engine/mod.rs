//! codehead's own agent engine: threads, agents, harness sessions, agent messages.

pub(crate) mod accounts;
pub(crate) mod acp;
pub(crate) mod auth;
pub(crate) mod bench;
pub(crate) mod build;
pub(crate) mod checkouts;
pub(crate) mod checks;
pub(crate) mod client;
pub(crate) mod codex;
pub(crate) mod comments;
pub(crate) mod density;
pub(crate) mod editor_link;
pub(crate) mod edits;
pub(crate) mod effects;
pub(crate) mod endpoints;
pub(crate) mod gh_rules;
pub(crate) mod guard;
pub(crate) mod harness;
pub(crate) mod harnesses;
pub(crate) mod host;
pub(crate) mod later_guard;
pub(crate) mod lefthook_remotes;
pub(crate) mod limits;
pub(crate) mod logins;
pub(crate) mod mcp;
pub(crate) mod mcp_bridge;
pub(crate) mod ref_guard;
pub(crate) mod remote;
pub(crate) mod remote_calls;
pub(crate) mod remote_rules;
pub(crate) mod repo_config;
pub(crate) mod repo_writes;
pub(crate) mod roster;
pub(crate) mod rpc_transport;
pub(crate) mod runs;
pub(crate) mod sandbox;
pub(crate) mod sequences;
pub(crate) mod servers;
pub(crate) mod setup_snapshot;
pub(crate) mod side_jobs;
pub(crate) mod space_remotes;
pub(crate) mod store;
pub(crate) mod subagents;
pub(crate) mod thread_create;
pub(crate) mod undo;
pub(crate) mod warm;

use std::path::{Path, PathBuf};

/// For tests that need the data dir to stay put. 0 test sets $`CODEHEAD_HOME`: it moves the dir of all tests.
#[cfg(test)]
pub(crate) static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The output of terminals the owner opened in the editor: agents never read it.
pub(crate) fn terminal_output_dir() -> PathBuf {
    data_dir().join("terminals")
}

/// Data dir: $`CODEHEAD_HOME`, else $`XDG_DATA_HOME/codehead`, else ~/.local/share/codehead.
pub(crate) fn data_dir() -> PathBuf {
    let own = std::env::var_os("CODEHEAD_HOME")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from);

    // tests never write to the owner's data dir: $CODEHEAD_HOME counts only inside temp, never an exported value
    if cfg!(test) {
        // temp dir: tests only
        return own
            .filter(|path| path.starts_with(std::env::temp_dir()))
            // temp dir: tests only
            .unwrap_or_else(|| std::env::temp_dir().join(test_dir_name()));
    }

    if let Some(home) = own {
        return home;
    }

    std::env::var_os("XDG_DATA_HOME")
        .filter(|path| !path.is_empty())
        .map_or_else(|| crate::infra::config::home().join(".local/share"), PathBuf::from)
        .join("codehead")
}

/// Config dir: $`XDG_CONFIG_HOME/codehead`, else ~/.config/codehead.
pub(crate) fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|path| !path.is_empty())
        .map_or_else(crate::infra::config::config_home, PathBuf::from)
        .join("codehead")
}

/// The home repo's codehead dir (synced to every device), else the config dir.
pub(crate) fn shared_dir() -> PathBuf {
    crate::infra::config::layout().unwrap_or_else(config_dir)
}

/// Logs of hosts and the thread view.
pub(crate) fn logs_dir() -> PathBuf {
    data_dir().join("logs")
}

/// Pid and start time: a sandbox's pid namespace gives the same small pids each run. Sweeps dirs older than a day.
fn test_dir_name() -> String {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();

    NAME.get_or_init(|| {
        let started = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_micros() % 1_000_000_000);

        sweep_test_dirs();
        format!("codehead-test-{}-{started}", std::process::id())
    })
    .clone()
}

/// Test dirs (`codehead-test-*`) of runs older than a day: gone.
fn sweep_test_dirs() {
    let day = std::time::Duration::from_hours(24);

    let stale = |entry: &std::fs::DirEntry| {
        entry.file_name().to_string_lossy().starts_with("codehead-test-")
            && entry
                .metadata()
                .and_then(|meta| meta.modified())
                .ok()
                .and_then(|at| at.elapsed().ok())
                .is_some_and(|age| age > day)
    };

    // temp dir: the stale test dirs, 0 file written
    for root in [std::env::temp_dir(), PathBuf::from("/tmp")] {
        let entries = std::fs::read_dir(&root).into_iter().flatten().flatten();

        for entry in entries.filter(|entry| stale(entry)) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Host sockets. Not under the data dir: a Unix socket path holds max. 104-108 bytes.
pub(crate) fn run_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("CODEHEAD_RUN").filter(|path| !path.is_empty()) {
        return PathBuf::from(dir);
    }

    // tests never bind sockets in the owner's run dir (short: a socket path holds max. 104 bytes)
    if cfg!(test) {
        // temp dir: tests only
        return PathBuf::from("/tmp").join(test_dir_name());
    }

    owner_run_dir(
        std::env::var_os(HOST_RUN_VAR),
        std::env::var_os("XDG_RUNTIME_DIR"),
        // temp dir: 0 XDG_RUNTIME_DIR; `ensure_run_dir` checks owner and mode
        &std::env::temp_dir(),
    )
}

/// The host's run dir in an agent's env: from its own TMPDIR a sandboxed agent finds 0 host socket.
pub(crate) const HOST_RUN_VAR: &str = "CODEHEAD_HOST_RUN";

/// The run dir outside tests: `HOST_RUN` (in an agent), else RUNTIME/codehead, else TEMP/codehead-<uid>.
fn owner_run_dir(host_run: Option<std::ffi::OsString>, runtime: Option<std::ffi::OsString>, temp: &Path) -> PathBuf {
    if let Some(dir) = host_run.filter(|path| !path.is_empty()) {
        return PathBuf::from(dir);
    }

    match runtime.filter(|path| !path.is_empty()) {
        Some(runtime) => PathBuf::from(runtime).join("codehead"),
        // temp dir: 0 XDG_RUNTIME_DIR; `ensure_run_dir` checks owner and mode (SAFETY: getuid cannot fail)
        None => temp.join(format!("codehead-{}", unsafe { libc::getuid() })),
    }
}

/// Err: another user owns it or others may write in it (their sockets would answer as hosts).
pub(crate) fn ensure_run_dir() -> Result<PathBuf, String> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};

    let dir = run_dir();

    if !dir.is_dir() {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
            .map_err(|error| format!("{}: {error}", dir.display()))?;
    }

    let meta = std::fs::symlink_metadata(&dir).map_err(|error| format!("{}: {error}", dir.display()))?;

    // SAFETY: getuid has 0 failure modes.
    let uid = unsafe { libc::getuid() };
    if !meta.is_dir() || meta.uid() != uid {
        return Err(format!("{}: not a dir of this user", dir.display()));
    }

    if meta.mode() & 0o077 != 0 {
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|error| format!("{}: {error}", dir.display()))?;
    }

    Ok(dir)
}

/// Never in `/tmp`, where an agent plants a link at a name it guesses. Err: 0 run dir of this user.
pub(crate) fn host_temp(name: &str) -> Result<PathBuf, String> {
    ensure_host_temp_dir().map(|dir| dir.join(name))
}

/// Every sandbox hides this dir: the owner's prompt, another thread's index copy and setup log live there.
pub(crate) fn ensure_host_temp_dir() -> Result<PathBuf, String> {
    use std::os::unix::fs::DirBuilderExt;

    static SWEPT: std::sync::Once = std::sync::Once::new();

    let dir = ensure_run_dir()?.join("host");

    match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
        Err(error) if error.kind() != std::io::ErrorKind::AlreadyExists => {
            return Err(format!("{}: {error}", dir.display()));
        }
        _ => {}
    }

    if !std::fs::symlink_metadata(&dir).is_ok_and(|meta| meta.is_dir()) {
        return Err(format!("{}: no dir", dir.display()));
    }

    SWEPT.call_once(|| sweep_host_temp(&dir));

    Ok(dir)
}

/// Host temp files older than a day (left by a crash; a live one lasts seconds to hours): gone.
fn sweep_host_temp(dir: &Path) {
    let day = std::time::Duration::from_hours(24);

    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        // a window lives for days; a dead one's socket goes with the 1st look at it
        let window = entry.file_name().to_string_lossy().starts_with(editor_link::PREFIX);

        let old = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|at| at.elapsed().ok())
            .is_some_and(|age| age > day);

        if old && !window {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// A rebuild deletes the running file: then the binary at the same path, else `codehead` on $PATH.
pub(crate) fn exe() -> PathBuf {
    let current = std::env::current_exe().ok();
    if let Some(path) = &current
        && path.exists()
    {
        return path.clone();
    }

    if let Some(rebuilt) = current
        .as_ref()
        .and_then(|path| path.to_str())
        .and_then(|text| text.strip_suffix(" (deleted)"))
        .map(PathBuf::from)
        && rebuilt.exists()
    {
        return rebuilt;
    }

    if let Some(on_path) = std::env::var_os("PATH")
        .into_iter()
        .flat_map(|value| std::env::split_paths(&value).collect::<Vec<_>>())
        .map(|directory| directory.join("codehead"))
        .find(|candidate| candidate.is_file())
    {
        return on_path;
    }

    current.unwrap_or_else(|| PathBuf::from("codehead"))
}

/// Milliseconds since the epoch.
pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since_epoch| since_epoch.as_millis() as u64)
}

/// Seconds since the epoch.
pub(crate) fn now_secs() -> u64 {
    now_ms() / 1000
}

/// 16 hex chars: 8 from the clock (sorts by creation), 8 random.
pub(crate) fn new_id() -> String {
    let mut random = [0u8; 4];

    if let Ok(mut file) = std::fs::File::open("/dev/urandom") {
        use std::io::Read;
        let _ = file.read_exact(&mut random);
    }

    format!(
        "{:08x}{:02x}{:02x}{:02x}{:02x}",
        (now_ms() / 1000) as u32,
        random[0],
        random[1],
        random[2],
        random[3]
    )
}

/// BODY under an exclusive `flock` on PATH: a read-modify-write of a file that hosts, views and the CLI share.
pub(crate) fn locked<T>(path: &std::path::Path, body: impl FnOnce() -> T) -> std::io::Result<T> {
    let held = lock(path, true)?;
    let result = body();

    drop(held);
    Ok(result)
}

/// An exclusive `flock`, held until the file drops. WAIT false: Err when another process holds it.
pub(crate) fn lock(path: &std::path::Path, wait: bool) -> std::io::Result<std::fs::File> {
    use std::os::fd::AsRawFd;

    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory)?;
    }

    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)?;

    let operation = if wait {
        libc::LOCK_EX
    } else {
        libc::LOCK_EX | libc::LOCK_NB
    };

    // SAFETY: flock(2) on an fd FILE owns; the lock ends when FILE closes.
    if unsafe { libc::flock(file.as_raw_fd(), operation) } != 0 {
        return Err(std::io::Error::last_os_error());
    }

    Ok(file)
}

/// 0 file: the default. A file that does not parse is set aside first, so the next save never overwrites it.
pub(crate) fn read_record<T: serde::de::DeserializeOwned + Default>(path: &std::path::Path) -> T {
    let Ok(bytes) = std::fs::read(path) else {
        return T::default();
    };
    if let Ok(value) = serde_json::from_slice(&bytes) {
        return value;
    }

    let mut aside = path.file_name().unwrap_or_default().to_os_string();

    aside.push(format!(".unreadable-{}", now_ms()));
    let _ = std::fs::rename(path, path.with_file_name(aside));

    T::default()
}

/// BYTES into PATH: all or nothing, also on a crash or power loss mid-write.
pub(crate) fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    write_with_mode(path, bytes, 0o644, true)
}

/// `write_atomic`, readable by the owner only.
pub(crate) fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    write_with_mode(path, bytes, 0o600, true)
}

/// 0 fsync, for the UI thread (an fsync can take 20 ms and more): a power loss may leave the file empty.
pub(crate) fn write_quick(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    write_with_mode(path, bytes, 0o644, false)
}

fn write_with_mode(path: &std::path::Path, bytes: &[u8], mode: u32, durable: bool) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;

    static WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory)?;
    }

    // per write: 2 threads of 1 process never share a temp file
    let count = WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut name = path.file_name().unwrap_or_default().to_os_string();

    name.push(format!(".tmp-{}-{count}", std::process::id()));
    let tmp = path.with_file_name(name);

    let written = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(mode)
        .open(&tmp)
        .and_then(|mut file| {
            file.write_all(bytes)?;

            if durable { file.sync_all() } else { Ok(()) }
        })
        .and_then(|()| std::fs::rename(&tmp, path))
        // the rename itself durable: the dir's entry on disk too
        .and_then(
            |()| match path.parent().filter(|dir| durable && !dir.as_os_str().is_empty()) {
                Some(dir) => std::fs::File::open(dir).and_then(|dir| dir.sync_all()),
                None => Ok(()),
            },
        );

    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }

    written
}

/// The UI's budget per step (a key, a draw, a tick, a screen change): longer = a hang.
pub(crate) const BUDGET: std::time::Duration = std::time::Duration::from_millis(20);

pub(crate) fn trace_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("CODEHEAD_TRACE").is_some_and(|value| !value.is_empty()))
}

/// The 1st frame is on screen: longer than BUDGET after the start → `SLOW … boot`.
pub(crate) fn first_frame() {
    static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    if DONE.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return;
    }

    let took = start_instant().elapsed();

    if took > BUDGET {
        trace(&format!(
            "SLOW {} cpu {} boot (1st frame)",
            took.as_millis(),
            thread_cpu().as_millis()
        ));
    }
}

static TRANSITION: std::sync::Mutex<Option<(std::time::Instant, &'static str)>> = std::sync::Mutex::new(None);

/// A screen change LABEL starts; the next screen's 1st frame ends it ([`transition_end`]).
pub(crate) fn transition_begin(label: &'static str) {
    *TRANSITION.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some((std::time::Instant::now(), label));
}

/// A screen's 1st frame: the screen change under way, longer than BUDGET → `SLOW <ms> <label>`.
pub(crate) fn transition_end() {
    let Some((at, label)) = TRANSITION
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()
    else {
        return;
    };

    let took = at.elapsed();

    if took > BUDGET {
        trace(&format!("SLOW {} {label}", took.as_millis()));
    }
}

fn start_instant() -> std::time::Instant {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    *START.get_or_init(std::time::Instant::now)
}

/// A UI step longer than BUDGET puts `SLOW <ms> <label>` in the trace ($`CODEHEAD_TRACE=1`). LABEL runs only then.
pub(crate) struct Watch<F: FnOnce() -> String> {
    at: std::time::Instant,
    cpu: std::time::Duration,
    label: Option<F>,
}

pub(crate) fn watch<F: FnOnce() -> String>(label: F) -> Watch<F> {
    let on = trace_on();

    Watch {
        at: std::time::Instant::now(),
        cpu: if on { thread_cpu() } else { std::time::Duration::ZERO },
        label: on.then_some(label),
    }
}

/// CPU time of the calling thread: a step's own work (wall time also holds waits and a busy machine).
pub(crate) fn thread_cpu() -> std::time::Duration {
    let mut spec = libc::timespec { tv_sec: 0, tv_nsec: 0 };

    // SAFETY: SPEC is a valid timespec; the clock id is a constant.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &raw mut spec) };
    std::time::Duration::new(spec.tv_sec as u64, spec.tv_nsec as u32)
}

/// $`CODEHEAD_TRACE=all`: every watched step in the trace, not only the slow ones.
fn trace_all() -> bool {
    static ALL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ALL.get_or_init(|| std::env::var("CODEHEAD_TRACE").is_ok_and(|value| value == "all"))
}

impl<F: FnOnce() -> String> Drop for Watch<F> {
    fn drop(&mut self) {
        let took = self.at.elapsed();

        trace_elapsed(took, self);
    }
}

/// $`CODEHEAD_TRACE=1`: `<ms since start> <label>` lines in logs/trace.log (boot and redraw timing).
pub(crate) fn trace(label: &str) {
    use std::io::Write;

    let start = start_instant();

    if !trace_on() {
        return;
    }

    let _ = std::fs::create_dir_all(logs_dir());

    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(logs_dir().join("trace.log"))
    {
        let _ = writeln!(
            file,
            "{:>6} {:>4} {label}",
            start.elapsed().as_millis(),
            thread_cpu().as_millis()
        );
    }
}

fn trace_elapsed<F: FnOnce() -> String>(took: std::time::Duration, watch: &mut Watch<F>) {
    if (took > BUDGET || trace_all())
        && let Some(label) = watch.label.take()
    {
        let tag = if took > BUDGET { "SLOW" } else { "ok" };

        trace(&format!(
            "{tag} {} cpu {} {}",
            took.as_millis(),
            (thread_cpu().saturating_sub(watch.cpu)).as_millis(),
            label()
        ));
    }
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
