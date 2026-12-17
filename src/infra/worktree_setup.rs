//! A new worktree that works like the main checkout: gitignored local files copied in
//! (`.worktreeinclude`), a setup script run before the 1st agent turn, a block of 10 ports per
//! thread, a teardown script before the worktree goes.
//!
//! - `.worktreeinclude` (repo root, 1 path per line, `#` comments): files / dirs copied from the
//!   main checkout (APFS clone on macOS, reflink where the file system has it). 0 file: every
//!   gitignored `.env*` file outside an ignored dir, in the root and below.
//! - setup: `.codehead/setup`, else `.agents/setup` (Amp), else `conductor.json` `scripts.setup`.
//! - teardown: `.codehead/teardown`, else `conductor.json` `scripts.archive`: as committed in the
//!   main checkout (the agent writes the worktree; a teardown runs outside the sandbox).
//! - env of both: `CODEHEAD_ROOT`, `CODEHEAD_WORKTREE`, `CODEHEAD_THREAD`, `CODEHEAD_BRANCH`,
//!   `CODEHEAD_PORT` (+ `CONDUCTOR_ROOT_PATH`, `_WORKSPACE_PATH`, `_WORKSPACE_NAME`, `_PORT`).

use crate::infra::git::stdout as git;
use std::fmt::Write as FormatWrite;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// 1st port of the 1st block; each thread gets PORTS ports.
pub(crate) const PORT_BASE: u16 = 40000;
pub(crate) const PORTS: u16 = 10;
/// A setup script runs this long at most.
const SETUP_MAX: Duration = Duration::from_mins(20);
/// Output of a script kept in the thread log.
const OUTPUT_MAX: usize = 4096;

/// Max. bytes of a script's log read back (its tail goes into `OUTPUT_MAX`).
const LOG_READ_MAX: u64 = 4 * 1024 * 1024;

/// Paths `.worktreeinclude` of REPO lists; 0 file: the gitignored `.env*` files outside an ignored dir.
pub(crate) fn includes(repo: &Path) -> Vec<String> {
    if let Some(status) = crate::infra::agent_files::read_text(repo, ".worktreeinclude") {
        return status
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(|line| line.trim_start_matches("./").trim_end_matches('/').to_string())
            .collect();
    }

    // `--directory` keeps an ignored dir (node_modules, target) as 1 line: 0 `.env` from inside one
    let ignored = git(repo, &["ls-files", "-oi", "--exclude-standard", "--directory"]).unwrap_or_default();
    let mut names: Vec<String> = ignored
        .lines()
        .filter(|path| path.rsplit('/').next().is_some_and(|name| name.starts_with(".env")))
        .map(str::to_string)
        .collect();

    names.sort();
    names
}

/// Copy PATH (relative) of REPO into WT: a clone where the file system can (APFS: `cp -c`,
/// Linux: `--reflink=auto`), else a plain copy. A path already in WT (tracked) stays.
fn copy_one(repo: &Path, checkout: &Path, path: &str) -> Result<bool, String> {
    // a linked parent (`link/id_ed25519`, `link` → `~/.ssh`) would copy a hidden file into the
    // next worktree: both sides inside their root, 0 link followed (`cp -P`)
    let agent_files = crate::infra::agent_files::inside;
    let (Some(src), Some(dst)) = (agent_files(repo, path), agent_files(checkout, path)) else {
        return Ok(false);
    };
    if std::fs::symlink_metadata(&src).is_err() || std::fs::symlink_metadata(&dst).is_ok() {
        return Ok(false);
    }

    if let Some(dir) = dst.parent() {
        std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    }

    let clone = if cfg!(target_os = "macos") {
        "-c"
    } else {
        "--reflink=auto"
    };

    let ok = |args: &[&str]| {
        Command::new("cp")
            .args(args)
            .arg(&src)
            .arg(&dst)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    };

    if ok(&[clone, "-R", "-P"]) || ok(&["-R", "-P"]) {
        Ok(true)
    } else {
        Err(format!("cp {path} failed"))
    }
}

/// Copy the include paths of REPO into the new worktree WT. Returns the copied paths.
pub(crate) fn copy_includes(repo: &Path, worktree: &Path) -> Vec<String> {
    includes(repo)
        .into_iter()
        .filter(|path| copy_one(repo, worktree, path).unwrap_or(false))
        .collect()
}

/// The include files of REPO a sandboxed setup emptied in WORKTREE (it copied them again from
/// REPO, where the sandbox hides them: an empty file): copied back from REPO. The paths.
pub(crate) fn restore_emptied(repo: &Path, worktree: &Path) -> Vec<String> {
    // the setup shaped WORKTREE: 0 symlink followed, 0 write outside it
    let empty = |path: &Path| std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() == 0);

    includes(repo)
        .into_iter()
        .filter(|path| crate::infra::agent_files::inside(worktree, path).is_some_and(|inner| empty(&inner)))
        .filter(|path| {
            crate::infra::agent_files::read_regular(repo, path)
                .filter(|bytes| !bytes.is_empty())
                .is_some_and(|bytes| crate::infra::agent_files::write_inside(worktree, path, &bytes).is_ok())
        })
        .collect()
}

/// The command of script KIND (`setup` / `teardown`) in WT: (argv, label, conductor-style).
pub(crate) fn script(checkout: &Path, kind: &str) -> Option<(Vec<String>, String, bool)> {
    let own = checkout.join(".codehead").join(kind);
    if own.is_file() {
        return Some((
            vec!["sh".into(), own.display().to_string()],
            format!(".codehead/{kind}"),
            false,
        ));
    }

    if kind == "setup" && checkout.join(".agents/setup").is_file() {
        return Some((
            vec!["sh".into(), checkout.join(".agents/setup").display().to_string()],
            ".agents/setup".into(),
            false,
        ));
    }

    conductor_script(&crate::infra::agent_files::read_text(checkout, "conductor.json")?, kind)
}

/// Script KIND of a `conductor.json` TEXT (its `teardown` is `archive`; 0 `resume` there).
fn conductor_script(text: &str, kind: &str) -> Option<(Vec<String>, String, bool)> {
    let key = if kind == "teardown" { "archive" } else { kind };
    let conductor: serde_json::Value = serde_json::from_str(text).ok()?;
    let cmd = conductor["scripts"][key]
        .as_str()
        .filter(|text| !text.trim().is_empty())?;

    Some((
        vec!["sh".into(), "-c".into(), cmd.to_string()],
        format!("conductor.json scripts.{key}"),
        true,
    ))
}

/// What a new worktree of REPO gets, 1 line for the new tab: the copied local files, the setup
/// script, the ports (`copies .env, .env.local · runs .codehead/setup · 10 ports`). Cached 5 s
/// per repo: the new tab draws it every frame, `includes` asks git per `.env` file.
pub(crate) fn recipe(repo: &Path) -> String {
    type Cache = Option<(PathBuf, Instant, String)>;
    static CACHE: std::sync::Mutex<Cache> = std::sync::Mutex::new(None);

    let mut cache = CACHE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((cached, at, text)) = cache.as_ref()
        && cached == repo
        && at.elapsed() < Duration::from_secs(5)
    {
        return text.clone();
    }

    let text = recipe_now(repo);

    *cache = Some((repo.to_path_buf(), Instant::now(), text.clone()));

    text
}

fn recipe_now(repo: &Path) -> String {
    let files = includes(repo);

    let copies = match files.len() {
        0 => "0 local files copied".to_string(),
        1..=3 => format!("copies {}", files.join(", ")),
        count => format!("copies {}, … ({count})", files[..2].join(", ")),
    };

    let setup =
        script(repo, "setup").map_or_else(|| "0 setup script".to_string(), |(_, label, _)| format!("runs {label}"));

    format!("{copies} · {setup} · {PORTS} ports")
}

/// The env of a script for thread ID: main checkout ROOT, worktree WT, BRANCH, PORT.
pub(crate) fn env(root: &Path, checkout: &Path, id: &str, branch: &str, port: Option<u16>) -> Vec<(String, String)> {
    // Conductor's workspace name; a detached checkout has 0 branch
    let workspace = if branch.is_empty() {
        checkout.file_name().unwrap_or_default().to_string_lossy().into_owned()
    } else {
        branch.to_string()
    };

    let mut env = vec![
        ("CODEHEAD_ROOT".to_string(), root.display().to_string()),
        ("CODEHEAD_WORKTREE".to_string(), checkout.display().to_string()),
        ("CODEHEAD_THREAD".to_string(), id.to_string()),
        ("CODEHEAD_BRANCH".to_string(), branch.to_string()),
        ("CONDUCTOR_ROOT_PATH".to_string(), root.display().to_string()),
        ("CONDUCTOR_WORKSPACE_PATH".to_string(), checkout.display().to_string()),
        ("CONDUCTOR_WORKSPACE_NAME".to_string(), workspace),
    ];

    if let Some(port) = port {
        env.push(("CODEHEAD_PORT".into(), port.to_string()));
        env.push(("CONDUCTOR_PORT".into(), port.to_string()));
    }

    // portless: the worktree's label (services the script starts get its URLs)
    if !branch.is_empty() && crate::infra::portless::active() {
        env.push(("PORTLESS_PREFIX".into(), crate::infra::portless::prefix(branch)));
    }

    env
}

/// Run ARGV in WT with ENV (stdout + stderr together), at most MAX. (ok, last `OUTPUT_MAX` bytes).
/// WRAP: the command of a program (`Command::new`, or one in a sandbox).
pub(crate) fn run(
    argv: &[String],
    worktree: &Path,
    env: &[(String, String)],
    (max, wrap): (Duration, &dyn Fn(&str) -> Command),
) -> (bool, String) {
    use std::os::unix::process::CommandExt;

    // a file, not a pipe: a service the script starts (`npm run dev &`) outlives it and keeps
    // its output open; only a timeout ends the group

    // 1 log per run: 2 runs in the same ms (tests in parallel) never share 1 file
    static RUNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let run = RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);

    // the run dir (hidden from agents), a new file (2nd guard), read back through its own fd
    let Ok(log) = crate::engine::host_temp(&format!(
        "setup-{}-{}-{run}.log",
        std::process::id(),
        crate::engine::now_ms()
    )) else {
        return (false, "0 log file".into());
    };
    let Ok(file) = new_log(&log) else {
        return (false, "0 log file".into());
    };
    let (Ok(err), Ok(reader)) = (file.try_clone(), file.try_clone()) else {
        return (false, "0 log file".into());
    };

    let child = wrap(&argv[0])
        .args(&argv[1..])
        .current_dir(worktree)
        .envs(env.iter().cloned())
        .stdin(Stdio::null())
        .stdout(file)
        .stderr(err)
        .process_group(0)
        .spawn();

    let mut child = match child {
        Ok(child) => child,
        Err(error) => return (false, format!("{}: {error}", argv.join(" "))),
    };

    let start = Instant::now();
    let mut timed_out = false;

    let ok = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if start.elapsed() > max => {
                // the whole group: the script's children too
                crate::infra::process::kill_group(child.id());
                let _ = child.wait();

                timed_out = true;

                break false;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(200)),
            Err(_) => break false,
        }
    };

    // bytes: 1 non-UTF-8 byte (a progress bar) never hides the whole output
    let mut out = String::from_utf8_lossy(&read_log(&reader)).into_owned();
    let _ = std::fs::remove_file(&log);

    if timed_out {
        let _ = write!(out, "\n… stopped after {} min", max.as_secs() / 60);
    }

    let cut = out.ceil_char_boundary(out.len().saturating_sub(OUTPUT_MAX));

    (ok, out[cut..].to_string())
}

/// The setup of thread T (blocking), each program through WRAP: (label, ok, output). None: 0
/// setup script.
pub(crate) fn run_setup(
    thread: &crate::engine::store::Thread,
    wrap: &dyn Fn(&str) -> Command,
) -> Option<(String, bool, String)> {
    let work_tree = PathBuf::from(thread.worktree.as_deref()?);
    let (argv, label, _) = script(&work_tree, "setup")?;
    let env = env(
        Path::new(&thread.dir),
        &work_tree,
        &thread.id,
        thread.branch.as_deref().unwrap_or_default(),
        thread.port,
    );
    let (ok, out) = run(&argv, &work_tree, &env, (SETUP_MAX, wrap));

    Some((label, ok, out))
}

/// The command of script KIND as committed at COMMIT (the worktree's base commit) in the repo of
/// ROOT: never the worktree's copy. A teardown and a resume run after the agent wrote the
/// worktree, outside the sandbox: the agent's version of them would run as the owner.
pub(crate) fn committed_script(root: &Path, commit: &str, kind: &str) -> Option<(Vec<String>, String, bool)> {
    let show = |path: &str| git(root, &["show", &format!("{commit}:{path}")]).filter(|text| !text.trim().is_empty());
    let own = format!(".codehead/{kind}");
    if let Some(text) = show(&own) {
        return Some((vec!["sh".into(), "-c".into(), text, own.clone()], own, false));
    }

    conductor_script(&show("conductor.json")?, kind)
}

/// The teardown of thread T before its worktree goes (blocking, 2 min max): the committed one
/// of its main checkout (`committed_script`). None: 0 script.
pub(crate) fn run_teardown(thread: &crate::engine::store::Thread) -> Option<(String, bool, String)> {
    let checkout = PathBuf::from(thread.worktree.as_deref()?);
    let (argv, label, _) = committed_script(
        Path::new(&thread.dir),
        // 0 recorded base: 0 teardown (HEAD's branch may be one the agent moved)
        thread.base_commit.as_deref()?,
        "teardown",
    )?;
    let env = env(
        Path::new(&thread.dir),
        &checkout,
        &thread.id,
        thread.branch.as_deref().unwrap_or_default(),
        thread.port,
    );
    let (ok, out) = run(
        &argv,
        &checkout,
        &env,
        (Duration::from_secs(120), &|program| Command::new(program)),
    );

    Some((label, ok, out))
}

/// Files that mark a dev server (or another listener) in a repo.
const SERVER_MARKS: [&str; 7] = [
    "package.json",
    "Procfile",
    "compose.yaml",
    "docker-compose.yml",
    "manage.py",
    "Gemfile",
    "deno.json",
];

/// DIR (or a folder in it) holds a dev server: the agents get the ports of the thread.
pub(crate) fn serves(dir: &Path) -> bool {
    let marked = |folder: &Path| SERVER_MARKS.iter().any(|mark| folder.join(mark).is_file());
    let folders = std::fs::read_dir(dir).into_iter().flatten().flatten();

    marked(dir)
        || folders.map(|entry| entry.path()).any(|path| {
            path.is_dir()
                && !path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with('.'))
                && marked(&path)
        })
}

/// The lowest port block no other thread holds.
pub(crate) fn free_port(threads: &[crate::engine::store::Thread]) -> u16 {
    let used: Vec<u16> = threads
        .iter()
        .filter(|thread| thread.state != "archived")
        .filter_map(|thread| thread.port)
        .collect();

    (0..2000u16)
        .map(|block| PORT_BASE + block * PORTS)
        .find(|port| !used.contains(port))
        .unwrap_or(PORT_BASE)
}

/// The base a new worktree branch starts from: `origin/<default>` after a fetch, else HEAD.
pub(crate) fn new_branch_base(repo: &Path) -> String {
    if git(repo, &["remote"]).is_some_and(|remotes| remotes.lines().any(|line| line == "origin")) {
        let _ = crate::infra::git::run(repo, &["fetch", "-q", "origin"], None, None);
    }

    let def = git(repo, &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"])
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
        .or_else(|| {
            ["origin/main", "origin/master"]
                .into_iter()
                .find(|rev| git(repo, &["rev-parse", "--verify", "--quiet", rev]).is_some())
                .map(String::from)
        });

    def.unwrap_or_else(|| "HEAD".into())
}

/// A new log file at PATH, owner only, read + write (the read goes through a clone of its fd): Err when anything is there already (a link too).
fn new_log(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;

    // host file: create_new: a planted link fails, never written through
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

/// The log the script wrote, read through FILE: its last `LOG_READ_MAX` bytes. `pread`: the
/// fd shares its offset with a service the script left running, a seek would move its writes.
fn read_log(file: &std::fs::File) -> Vec<u8> {
    use std::os::unix::fs::FileExt;

    let length = file.metadata().map_or(0, |meta| meta.len());
    let start = length.saturating_sub(LOG_READ_MAX);
    let mut bytes = vec![0; usize::try_from(length - start).unwrap_or_default()];
    let mut filled = 0;

    while filled < bytes.len() {
        match file.read_at(&mut bytes[filled..], start + filled as u64) {
            Ok(0) | Err(_) => break,
            Ok(read) => filled += read,
        }
    }

    bytes.truncate(filled);

    bytes
}

#[cfg(test)]
#[path = "worktree_setup_tests.rs"]
mod tests;
