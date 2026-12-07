//! The repo writes of a sandboxed agent (`infra::shim_writes`): `packed-refs`, `.git/config`
//! and the peers' git dirs stay read only in the sandbox. The host runs these calls at the
//! thread's checkout, with the guards of a remote call (`remote_calls`).
//!
//! Refused: a remote-tracking ref (the review base), a rename of a checked-out branch (codehead
//! finds a thread's branch by name), the removal of a live thread's worktree, a maintenance
//! schedule. Asked: a forced removal, a move, a submodule change. After the call a config change
//! beyond the call's own keys is undone (`Snapshot`).

use std::path::{Path, PathBuf};

use crate::infra::shim_writes::short;

use super::repo_config::Gate;

/// Config keys a repo write sets besides `repo_config`'s safe keys (sparse checkout).
const OWN_KEYS: [&str; 5] = [
    "core.sparsecheckout",
    "core.sparsecheckoutcone",
    "index.sparse",
    "extensions.worktreeconfig",
    "core.repositoryformatversion",
];

/// Submodule keys `git submodule` sets (never `update`: `!command` runs a program).
const SUBMODULE_KEYS: [&str; 6] = ["url", "active", "branch", "fetchrecursesubmodules", "ignore", "shallow"];

/// ARGS (subcommand first) of an agent in HERE, run at ROOT (the thread's checkout around HERE)
/// → its gate and its args, each path absolute. Err: never run.
pub(crate) fn gate(args: &[String], here: &Path, root: &Path) -> Result<(Gate, Vec<String>), String> {
    gate_with(args, here, root, &live_checkouts)
}

/// `gate` with LIVE: the checkouts of the threads that are not archived.
pub(crate) fn gate_with(
    args: &[String],
    here: &Path,
    root: &Path,
    live: &dyn Fn() -> Vec<PathBuf>,
) -> Result<(Gate, Vec<String>), String> {
    let Some((sub, rest)) = args.split_first() else {
        return Err("git: 0 subcommand".into());
    };

    let gate = match sub.as_str() {
        "branch" => branch_gate(rest, root)?,
        "update-ref" => ref_gate(rest)?,
        "worktree" => return worktree_gate(rest, here, live),
        "submodule" => Gate::Ask(format!(
            "git submodule {}: clones or changes submodules outside the sandbox, with the owner's keys",
            action(rest).unwrap_or_default()
        )),
        other => plain_gate(other, rest)?,
    };

    Ok((gate, args.to_vec()))
}

/// The 1st word of ARGS that is no option.
fn action(args: &[String]) -> Option<&str> {
    args.iter().find(|word| !word.starts_with('-')).map(String::as_str)
}

/// SUB ARGS that run at once or never: a tag's delete, gc, `maintenance run`, sparse checkout.
fn plain_gate(sub: &str, args: &[String]) -> Result<Gate, String> {
    let flag = |names: &[&str]| args.iter().any(|word| names.contains(&word.as_str()));

    let why = match sub {
        "tag" if !flag(&["-d", "--delete"]) => "only -d through the host",
        "maintenance" if action(args) != Some("run") => "only `run` (a schedule runs outside the sandbox)",
        "sparse-checkout" if flag(&["--stdin"]) => "0 stdin through the host, name the dirs",
        "tag" | "gc" | "pack-refs" | "maintenance" | "sparse-checkout" => return Ok(Gate::Run),
        _ => "not run by the host",
    };

    Err(format!("git {sub}: {why}"))
}

/// `git branch` ARGS at ROOT: 0 remote-tracking ref, 0 rename of a checked-out branch.
fn branch_gate(args: &[String], root: &Path) -> Result<Gate, String> {
    let has = |long: &str, letters: &[char]| args.iter().any(|word| word == long || short(word, letters));

    if has("--remotes", &['r']) || has("--all", &['a']) {
        return Err("git branch -r: remote-tracking refs stay read only (the review base)".into());
    }

    if !has("--move", &['m', 'M']) {
        return Ok(Gate::Run);
    }

    let names: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|word| !word.starts_with('-'))
        .collect();

    let [old, _] = names.as_slice() else {
        return Err(
            "git branch -m NEW renames the checked-out branch: codehead finds a thread's branch by name".into(),
        );
    };

    match checked_out(root, old) {
        Some(dir) => Err(format!(
            "git branch -m {old}: checked out in {dir}, codehead finds a thread's branch by name"
        )),
        None => Ok(Gate::Run),
    }
}

/// The worktree (of the repo at ROOT) that has BRANCH checked out.
fn checked_out(root: &Path, branch: &str) -> Option<String> {
    let list = crate::infra::git::stdout(root, &["worktree", "list", "--porcelain"])?;
    let wanted = format!("branch refs/heads/{branch}");
    let mut dir = None;

    for line in list.lines() {
        if let Some(path) = line.strip_prefix("worktree ") {
            dir = Some(path.to_string());
        } else if line == wanted {
            return dir;
        }
    }

    None
}

/// `git update-ref` ARGS: only `-d` of a ref under `refs/`, outside `refs/remotes/`.
fn ref_gate(args: &[String]) -> Result<Gate, String> {
    if !args.iter().any(|word| word == "-d") {
        return Err("git update-ref: only -d through the host".into());
    }

    let mut words = args.iter();
    let mut names = Vec::new();

    while let Some(word) = words.next() {
        if word == "-m" {
            words.next();
        } else if !word.starts_with('-') {
            names.push(word.as_str());
        }
    }

    match names.first() {
        Some(name) if name.starts_with("refs/") && !name.starts_with("refs/remotes/") => Ok(Gate::Run),
        Some(name) => Err(format!(
            "git update-ref -d {name}: only a ref under refs/, never refs/remotes/ (the review base)"
        )),
        None => Err("git update-ref -d: 0 ref named".into()),
    }
}

/// `git worktree` ARGS of an agent in HERE: prune at once; remove, move and repair with their
/// paths absolute. 0 removal or move of a LIVE thread's checkout.
fn worktree_gate(args: &[String], here: &Path, live: &dyn Fn() -> Vec<PathBuf>) -> Result<(Gate, Vec<String>), String> {
    let Some(at) = args.iter().position(|word| !word.starts_with('-')) else {
        return Err("git worktree: 0 action".into());
    };

    let action = args[at].as_str();
    let mut out = vec!["worktree".to_string()];
    let mut paths = Vec::new();

    for (i, word) in args.iter().enumerate() {
        if action == "prune" || i <= at || word.starts_with('-') {
            out.push(word.clone());
            continue;
        }

        let path = here.join(word);

        out.push(path.display().to_string());
        paths.push(path);
    }

    let force = args.iter().any(|word| word == "--force" || word == "-f");

    let gate = match (action, paths.as_slice()) {
        ("prune" | "repair", []) => Gate::Run,
        ("repair", _) => Gate::Ask(format!(
            "git worktree repair: rewrites the git pointers of {}",
            shown(&paths)
        )),
        ("remove", [path]) => {
            live_guard(path, live)?;

            if force {
                Gate::Ask(format!(
                    "git worktree remove --force: deletes {} with its changes",
                    shown(&paths)
                ))
            } else {
                Gate::Run
            }
        }
        ("move", [path, to]) => {
            live_guard(path, live)?;
            Gate::Ask(format!("git worktree move: to {}, outside the sandbox", to.display()))
        }
        _ => return Err(format!("git worktree {action}: not run by the host")),
    };

    Ok((gate, out))
}

/// Err when PATH is the checkout of a LIVE thread.
fn live_guard(path: &Path, live: &dyn Fn() -> Vec<PathBuf>) -> Result<(), String> {
    let real = |dir: &Path| dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let path = real(path);

    if live().iter().any(|dir| real(dir) == path) {
        return Err(format!(
            "{}: the worktree of a live thread (archive the thread first)",
            path.display()
        ));
    }

    Ok(())
}

/// PATHS for a message.
fn shown(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The checkouts of every thread that is not archived or deleted, sub-threads too.
fn live_checkouts() -> Vec<PathBuf> {
    super::store::records()
        .into_iter()
        .filter(|thread| thread.state != "archived" && thread.state != "deleted")
        .flat_map(|thread| thread.all_checkouts())
        .map(|checkout| PathBuf::from(checkout.dir))
        .collect()
}

/// The config files a repo write may change (the shared `config`, the worktree's
/// `config.worktree`) with their bytes before the call.
pub(crate) struct Snapshot {
    files: Vec<(PathBuf, Option<Vec<u8>>)>,
}

impl Snapshot {
    /// The config files of the repo at ROOT, now.
    pub(crate) fn take(root: &Path) -> Snapshot {
        let dirs = crate::infra::git::stdout(
            root,
            &["rev-parse", "--path-format=absolute", "--git-common-dir", "--git-dir"],
        )
        .unwrap_or_default();

        let mut lines = dirs.lines().map(PathBuf::from);
        let files = [
            lines.next().map(|common| common.join("config")),
            lines.next().map(|git_dir| git_dir.join("config.worktree")),
        ];

        Snapshot {
            files: files.into_iter().flatten().map(with_bytes).collect(),
        }
    }

    /// Err(why): a file changed beyond the call's own keys, its bytes back as they were.
    pub(crate) fn keep(&self) -> Result<(), String> {
        let undone: Vec<String> = self
            .files
            .iter()
            .filter_map(|(path, before)| undo(path, before.as_deref()))
            .collect();

        if undone.is_empty() {
            return Ok(());
        }

        Err(format!(
            "codehead: the call changed config beyond its own keys, change undone: {}",
            undone.join("; ")
        ))
    }
}

/// PATH with its bytes now (None: 0 such file).
fn with_bytes(path: PathBuf) -> (PathBuf, Option<Vec<u8>>) {
    let bytes = std::fs::read(&path).ok();

    (path, bytes)
}

/// PATH back to BEFORE when it changed beyond a repo write's own keys: the path and those keys.
fn undo(path: &Path, before: Option<&[u8]>) -> Option<String> {
    let after = std::fs::read(path).ok();

    if after.as_deref() == before {
        return None;
    }

    let keys = beyond(&pairs(before), &pairs(after.as_deref()));

    if keys.is_empty() {
        return None;
    }

    let _ = match before {
        Some(bytes) => std::fs::write(path, bytes),
        None => std::fs::remove_file(path),
    };

    Some(format!("{} ({})", path.display(), keys.join(", ")))
}

/// The `key, value` pairs of config BYTES (git parses them).
fn pairs(bytes: Option<&[u8]>) -> Vec<(String, String)> {
    let Some(bytes) = bytes else {
        return Vec::new();
    };

    let listed = crate::infra::git::run(
        Path::new("/"),
        &["config", "--file", "-", "--list", "-z"],
        None,
        Some(bytes),
    );

    listed.map_or_default(|text| {
        text.split('\0')
            .filter(|entry| !entry.is_empty())
            .map(|entry| {
                let (key, value) = entry.split_once('\n').unwrap_or((entry, ""));

                (key.to_string(), value.to_string())
            })
            .collect()
    })
}

/// The keys of AFTER that change BEFORE beyond a repo write's own keys.
pub(crate) fn beyond(before: &[(String, String)], after: &[(String, String)]) -> Vec<String> {
    let added = after
        .iter()
        .filter(|pair| !before.contains(pair))
        .filter(|(key, value)| !allowed_new(key, value, before));
    let removed = before
        .iter()
        .filter(|pair| !after.contains(pair))
        .filter(|(key, _)| !allowed_gone(key));

    added.chain(removed).map(|(key, _)| key.clone()).collect()
}

/// KEY = VALUE is one a repo write sets: a safe key, a sparse or submodule key, an upstream
/// to a remote of BEFORE, or a copy of a pair of BEFORE under another name (a branch's rename).
fn allowed_new(key: &str, value: &str, before: &[(String, String)]) -> bool {
    let (section, name) = parts(key);
    let remote = value == "." || before.iter().any(|(other, _)| *other == format!("remote.{value}.url"));
    let copied = key.matches('.').count() > 1
        && before
            .iter()
            .any(|(other, old)| old == value && other.matches('.').count() > 1 && parts(other) == (section, name));

    super::repo_config::safe_key(key)
        || OWN_KEYS.contains(&key)
        || section == "submodule" && SUBMODULE_KEYS.contains(&name)
        || section == "branch" && matches!(name, "remote" | "pushremote") && remote
        || copied
}

/// KEY is one a repo write removes: a branch's or a submodule's, or 1 it sets.
fn allowed_gone(key: &str) -> bool {
    let (section, _) = parts(key);

    matches!(section, "branch" | "submodule") || OWN_KEYS.contains(&key) || super::repo_config::safe_key(key)
}

/// KEY's section and variable name (`branch.a.b.merge`: `branch`, `merge`).
fn parts(key: &str) -> (&str, &str) {
    let section = key.split('.').next().unwrap_or_default();
    let name = key.rsplit('.').next().unwrap_or_default();

    (section, name)
}

#[cfg(test)]
#[path = "repo_writes_tests.rs"]
mod tests;
