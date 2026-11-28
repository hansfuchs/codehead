//! A new worktree that works like the main checkout: gitignored local files copied in
//! (`.worktreeinclude`), a setup script run before the 1st agent turn, a block of 10 ports per
//! thread, a teardown script before the worktree goes.
//!
//! - `.worktreeinclude` (repo root, 1 path per line, `#` comments): files / dirs copied from the
//!   main checkout (APFS clone on macOS, reflink where the file system has it). 0 file: every
//!   gitignored `.env*` file of the root.
//! - setup: `.codehead/setup`, else `.agents/setup` (Amp), else `conductor.json` `scripts.setup`.
//! - teardown: `.codehead/teardown`, else `conductor.json` `scripts.archive`: as committed in the
//!   main checkout (the agent writes the worktree; a teardown runs outside the sandbox).
//! - env of both: `CODEHEAD_ROOT`, `CODEHEAD_WORKTREE`, `CODEHEAD_THREAD`, `CODEHEAD_BRANCH`,
//!   `CODEHEAD_PORT` (+ `CONDUCTOR_ROOT_PATH`, `CONDUCTOR_PORT` for conductor.json scripts).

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

/// Paths `.worktreeinclude` of REPO lists; 0 file: the gitignored `.env*` files of the root.
pub(crate) fn includes(repo: &Path) -> Vec<String> {
    if let Ok(status) = std::fs::read_to_string(repo.join(".worktreeinclude")) {
        return status
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(|line| line.trim_start_matches("./").trim_end_matches('/').to_string())
            .collect();
    }

    let Ok(rd) = std::fs::read_dir(repo) else {
        return Vec::new();
    };

    let mut names: Vec<String> = rd
        .flatten()
        .filter(|entry| entry.path().is_file())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".env"))
        .filter(|name| crate::infra::git::run(repo, &["check-ignore", "-q", name], None, None).is_ok())
        .collect();

    names.sort();
    names
}

/// Copy PATH (relative) of REPO into WT: a clone where the file system can (APFS: `cp -c`,
/// Linux: `--reflink=auto`), else a plain copy. A path already in WT (tracked) stays.
fn copy_one(repo: &Path, checkout: &Path, path: &str) -> Result<bool, String> {
    let (src, dst) = (repo.join(path), checkout.join(path));

    if !src.exists() || dst.exists() || path.contains("..") {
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

    if ok(&[clone, "-R"]) || ok(&["-R"]) {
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

    conductor_script(&std::fs::read_to_string(checkout.join("conductor.json")).ok()?, kind)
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
    let mut env = vec![
        ("CODEHEAD_ROOT".to_string(), root.display().to_string()),
        ("CODEHEAD_WORKTREE".to_string(), checkout.display().to_string()),
        ("CODEHEAD_THREAD".to_string(), id.to_string()),
        ("CODEHEAD_BRANCH".to_string(), branch.to_string()),
        ("CONDUCTOR_ROOT_PATH".to_string(), root.display().to_string()),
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
pub(crate) fn run(argv: &[String], worktree: &Path, env: &[(String, String)], max: Duration) -> (bool, String) {
    use std::os::unix::process::CommandExt;

    // a file, not a pipe: a service the script starts (`npm run dev &`) outlives it and keeps
    // its output open; only a timeout ends the group

    // 1 log per run: 2 runs in the same ms (tests in parallel) never share 1 file
    static RUNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let run = RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let log = std::env::temp_dir().join(format!(
        "codehead-setup-{}-{}-{run}.log",
        std::process::id(),
        crate::engine::now_ms()
    ));

    let Ok(file) = std::fs::File::create(&log) else {
        return (false, "0 log file".into());
    };

    let Ok(err) = file.try_clone() else {
        return (false, "0 log file".into());
    };

    let child = Command::new(&argv[0])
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
    let mut out = String::from_utf8_lossy(&std::fs::read(&log).unwrap_or_default()).into_owned();
    let _ = std::fs::remove_file(&log);

    if timed_out {
        let _ = write!(out, "\n… stopped after {} min", max.as_secs() / 60);
    }

    let cut = out.ceil_char_boundary(out.len().saturating_sub(OUTPUT_MAX));

    (ok, out[cut..].to_string())
}

/// The setup of thread T (blocking): (label, ok, output). None: 0 setup script.
pub(crate) fn run_setup(thread: &crate::engine::store::Thread) -> Option<(String, bool, String)> {
    let work_tree = PathBuf::from(thread.worktree.as_deref()?);
    let (argv, label, _) = script(&work_tree, "setup")?;
    let env = env(
        Path::new(&thread.dir),
        &work_tree,
        &thread.id,
        thread.branch.as_deref().unwrap_or_default(),
        thread.port,
    );
    let (ok, out) = run(&argv, &work_tree, &env, SETUP_MAX);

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
    let (ok, out) = run(&argv, &checkout, &env, Duration::from_secs(120));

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

#[cfg(test)]
#[path = "worktree_setup_tests.rs"]
mod tests;
