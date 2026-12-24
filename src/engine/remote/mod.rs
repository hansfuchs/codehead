//! Remote threads (`ssh:<host>`, `provider:<name>`): the host runs on the box, a local relay stands in for it.

mod code;
mod on_box;
mod records;
mod relay;
mod upstream;

pub(crate) use on_box::main as box_main;
pub(crate) use relay::run as relay_main;
pub(crate) use upstream::forward_call;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::infra::sandbox::Tier;
use crate::infra::ssh::Target;

/// Set in the box's host (by `codehead remote up`): remote calls go back to the relay.
pub(crate) const MARK: &str = "CODEHEAD_REMOTE";

/// Where a remote thread's host runs, where its code lives on the box.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Remote {
    /// The tier as the settings wrote it: `ssh:box`, `provider:e2b`.
    pub tier: String,
    pub target: Target,
    /// The box's clone of the repo (0 forge remote: its `origin` is itself, fed by the relay).
    pub clone: String,
    /// The thread's worktree on the box.
    pub worktree: String,
    /// The box's run dir (its host socket, the upstream socket).
    pub run: String,
    /// The tree the last mirror wrote here: a local tree that differs holds the owner's edits, the next mirror waits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirrored: Option<String>,
    /// Bytes of the box's `events.jsonl` copied here: the next stream starts there (the local log has more lines).
    #[serde(default)]
    pub events: u64,
}

impl Remote {
    /// The box's host socket.
    pub(crate) fn socket(&self, id: &str) -> String {
        format!("{}/{id}.sock", self.run)
    }

    /// The box's end of the upstream socket.
    pub(crate) fn upstream(&self, id: &str) -> String {
        format!("{}/{id}.up", self.run)
    }

    /// The local path of PATH on the box (a path in the box's worktree → the local worktree).
    pub(crate) fn local_path(&self, path: &Path, local_worktree: &Path) -> Option<PathBuf> {
        let rest = path.strip_prefix(&self.worktree).ok()?;

        Some(local_worktree.join(rest))
    }
}

/// This process runs on a box, for a relay.
pub(crate) fn on_box() -> bool {
    std::env::var_os(MARK).is_some_and(|value| !value.is_empty())
}

/// The tier THREAD started with, else the settings'. On a box never a remote tier: its host runs the harnesses.
pub(crate) fn tier_of(thread: Option<&super::store::Thread>) -> Tier {
    let tier = thread
        .and_then(|thread| thread.sandbox.as_deref())
        .and_then(Tier::parse)
        .unwrap_or_else(crate::infra::sandbox::tier);
    if on_box() && tier.moves_host() {
        return Tier::Os;
    }

    tier
}

/// Thread ID keeps the tier of the settings from its 1st host start on.
pub(crate) fn stamp_tier(id: &str) {
    let Some(label) = super::store::load(id).as_ref().and_then(tier_label) else {
        return;
    };

    let _ = super::store::update(id, |thread| {
        thread.sandbox.get_or_insert(label);
    });
}

/// The tier label THREAD keeps from its 1st host start on. None: it has 1, or this is a box.
pub(crate) fn tier_label(thread: &super::store::Thread) -> Option<String> {
    tier_label_under(thread, &crate::infra::sandbox::tier())
}

/// `tier_label` under TIER (the device pick of the new-thread form) in place of the settings' tier.
pub(crate) fn tier_label_under(thread: &super::store::Thread, tier: &Tier) -> Option<String> {
    (!on_box() && thread.sandbox.is_none()).then(|| start_tier(thread, tier).label())
}

/// `os` for a thread that ran here already (its harness sessions live here) or has 0 worktree of its own.
pub(crate) fn start_tier(thread: &super::store::Thread, tier: &Tier) -> Tier {
    let own_worktree = thread.worktree.is_some() || thread.worktree_pending.is_some();
    if tier.moves_host() && (!thread.sessions.is_empty() || !own_worktree) {
        return Tier::Os;
    }

    tier.clone()
}

/// Err, before any box starts, for agents on a subscription account: their login lives on this machine only.
pub(crate) fn check_accounts(id: &str) -> Result<(), String> {
    let Some(thread) = super::store::load(id) else {
        return Ok(());
    };
    if !tier_of(Some(&thread)).moves_host() {
        return Ok(());
    }

    let space = crate::domain::spaces::find(thread.space.as_deref()).ok().flatten();

    let on_accounts: Vec<String> = thread
        .agents
        .iter()
        .filter_map(|name| {
            let agent = super::roster::get(name)?;
            let account = super::accounts::login_for(&agent, space.as_ref()).ok().flatten()?;

            Some(format!("{name} ({}@{account})", agent.harness))
        })
        .collect();
    if on_accounts.is_empty() {
        return Ok(());
    }

    Err(format!(
        "account agents run local only: {}. Run the thread local, or give it agents on the harness's own login",
        on_accounts.join(", ")
    ))
}

/// The host of thread ID runs on another box: a relay starts in its place.
pub(crate) fn moved(id: &str) -> bool {
    tier_of(super::store::load(id).as_ref()).moves_host()
}

/// How long the relay of thread ID may take: ssh, a push, the box's host. None: its host runs here.
pub(crate) fn start_max(id: &str) -> Option<Duration> {
    const CONNECT: Duration = Duration::from_secs(90);

    match tier_of(super::store::load(id).as_ref()) {
        // it boots a box first
        Tier::Provider(_) => Some(crate::infra::providers::SPAWN_MAX + CONNECT),
        tier => tier.moves_host().then_some(CONNECT),
    }
}

/// Tool NAME's OP on a box: the drafts and the review comments live on the owner's machine, 0 way back there.
pub(crate) fn refuse_on_box(name: &str, op: &str) -> Result<(), String> {
    if !matches!(name, "thread_create" | "review") {
        return Ok(());
    }

    Err(format!(
        "{name} {op}: not on a remote thread, the owner would never see it. Say it in your reply"
    ))
}

/// The upstream socket of thread ID on this machine (the relay listens).
pub(crate) fn upstream_socket(id: &str) -> PathBuf {
    super::run_dir().join(format!("{id}.up"))
}

/// The remote threads by local worktree, read at most every 2 s: each git call of the changes view asks.
fn remote_dirs() -> Vec<(PathBuf, String)> {
    type Cached = Option<(Instant, Vec<(PathBuf, String)>)>;

    static CACHE: Mutex<Cached> = Mutex::new(None);

    let Ok(mut cache) = CACHE.lock() else {
        return Vec::new();
    };
    if let Some((at, dirs)) = cache.as_ref()
        && at.elapsed() < Duration::from_secs(2)
    {
        return dirs.clone();
    }

    let dirs: Vec<(PathBuf, String)> = super::store::all()
        .into_iter()
        .filter(|thread| thread.remote.is_some())
        .filter_map(|thread| Some((PathBuf::from(thread.worktree.as_deref()?), thread.id)))
        .collect();

    *cache = Some((Instant::now(), dirs.clone()));

    dirs
}

/// The git subcommands the changes view reads with: they run in the box's worktree through the host RPC.
pub(crate) const GIT_READS: [&str; 13] = [
    "diff",
    "diff-index",
    "diff-files",
    "ls-files",
    "rev-parse",
    "rev-list",
    "merge-base",
    "symbolic-ref",
    "log",
    "show",
    "status",
    "cat-file",
    "for-each-ref",
];

/// None: run git here (DIR is 0 remote thread's worktree, or ARGS do more than read).
pub(crate) fn git_through_host(dir: &Path, args: &[&str]) -> Option<Result<String, String>> {
    if on_box() || !GIT_READS.contains(args.first()?) {
        return None;
    }

    let real = dir.canonicalize().ok()?;
    let id = remote_dirs()
        .into_iter()
        .find(|(worktree, _)| worktree.canonicalize().is_ok_and(|worktree| real.starts_with(worktree)))?
        .1;

    let request = serde_json::json!({"op": "git", "args": args});
    let reply = super::client::send_within(&id, &request, Duration::from_secs(10));

    // 0 host on the box now: the local mirror answers
    let reply = reply.ok()?;

    Some(match reply["code"].as_i64() {
        Some(0) => Ok(reply["stdout"].as_str().unwrap_or_default().to_string()),
        _ => Err(reply["stderr"]
            .as_str()
            .unwrap_or("git failed")
            .lines()
            .next()
            .unwrap_or("git failed")
            .to_string()),
    })
}

/// The host side of `op: git` {args}: ARGS in the thread's work dir when they only read.
pub(crate) fn host_git(work_dir: &Path, request: &serde_json::Value) -> serde_json::Value {
    let args: Vec<String> = request["args"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|arg| arg.as_str().map(String::from))
        .collect();
    if let Err(error) = check_read(&args) {
        return serde_json::json!({"ok": false, "error": error});
    }

    let mut all = vec![
        "--literal-pathspecs",
        "-c",
        "core.quotePath=false",
        "-c",
        "log.showSignature=false",
    ];

    all.extend(args.iter().map(String::as_str));

    match crate::infra::git::finished(work_dir, &all, &[], None, crate::infra::git::GIT_MAX) {
        Ok(out) => serde_json::json!({
            "ok": true,
            "code": out.code.unwrap_or(1),
            "stdout": String::from_utf8_lossy(&out.stdout),
            "stderr": String::from_utf8_lossy(&out.stderr),
        }),
        Err(error) => serde_json::json!({"ok": false, "error": error}),
    }
}

/// ARGS read only: a read subcommand, 0 option that writes a file or runs a program.
pub(crate) fn check_read(args: &[String]) -> Result<(), String> {
    let Some(sub) = args.first() else {
        return Err("git: 0 subcommand".into());
    };
    if !GIT_READS.contains(&sub.as_str()) {
        return Err(format!("git {sub}: not a read"));
    }

    // options that write a file, run a program or leave the repo; also as git's unique prefixes (`--outp=x`)
    let refused = [
        "--output",
        "--ext-diff",
        "--textconv",
        "--filters",
        "--no-index",
        "-c",
        "--exec",
        "--git-dir",
        "--work-tree",
    ];

    // `symbolic-ref NAME REF` writes NAME, `-d NAME` deletes it
    let deletes = args.iter().any(|arg| arg == "-d" || arg == "--delete");
    if sub == "symbolic-ref" && (deletes || args.iter().skip(1).filter(|arg| !arg.starts_with('-')).count() > 1) {
        return Err("git symbolic-ref NAME REF: writes, refused".into());
    }

    let named = |arg: &String, option: &str| {
        arg.starts_with(option) || (option.starts_with("--") && crate::engine::remote_rules::names_option(arg, option))
    };

    match args.iter().find(|arg| refused.iter().any(|option| named(arg, option))) {
        Some(arg) => Err(format!("git {sub} {arg}: refused")),
        None => Ok(()),
    }
}

/// The box's clone of THREAD's repo: a name from the repo's dir (letters, digits, `-`).
pub(crate) fn repo_key(repo: &Path) -> String {
    let name: String = repo
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '-'
            }
        })
        .collect();

    // a name in another script: 0 letter is left, an image tag never starts with `-`
    let name = Some(name.trim_matches('-'))
        .filter(|name| !name.is_empty())
        .unwrap_or("repo");

    format!(
        "{name}-{:08x}",
        crate::infra::sandbox::container::fnv(repo.as_os_str().as_encoded_bytes()) & 0xffff_ffff
    )
}

/// git ARGS in DIR (0 hook, 0 prompt): its stdout, trimmed.
pub(crate) fn git_in(dir: &Path, args: &[&str]) -> Result<String, String> {
    code::git(dir, args, &[])
}

/// THREAD's box goes with it (deleted): a provider's `delete`, in the background.
pub(crate) fn forget(thread: &super::store::Thread) {
    let Some(remote) = thread.remote.clone() else {
        return;
    };
    let Some(Tier::Provider(name)) = Tier::parse(&remote.tier) else {
        return;
    };

    let job = crate::infra::providers::Job {
        thread: thread.id.clone(),
        ..Default::default()
    };

    std::thread::spawn(move || {
        if let Err(error) = crate::infra::providers::run(&name, crate::infra::providers::Op::Delete, &job) {
            eprintln!("codehead: {error}");
        }
    });
}

#[cfg(test)]
#[path = "remote_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "remote_code_tests.rs"]
mod code_tests;
