//! The code of a remote thread, both ways, all git: the branch into the box's clone (`git push`
//! over ssh), the box's worktree back as commits + a snapshot commit of its files (`mirror`).
//! URL: git's URL of the box's clone (`box:/path`; tests: a local path).

use std::path::Path;

/// The box's clone as git reaches it: its URL, the ssh command with the box's options.
pub(crate) struct BoxClone {
    pub url: String,
    pub ssh: String,
}

impl BoxClone {
    pub(crate) fn of(remote: &super::Remote) -> BoxClone {
        BoxClone::at(&remote.target, &remote.clone)
    }

    /// The clone at PATH on TARGET.
    pub(crate) fn at(target: &crate::infra::ssh::Target, path: &str) -> BoxClone {
        BoxClone {
            url: target.git_url(path),
            ssh: crate::infra::ssh::git_ssh_command(Some(target)),
        }
    }

    fn env(&self) -> [(&str, &str); 1] {
        [("GIT_SSH_COMMAND", self.ssh.as_str())]
    }
}

/// The ref of the box's worktree snapshot of thread ID (on the box), and where it lands here.
pub(crate) fn snapshot_ref(id: &str) -> String {
    format!("refs/codehead/snapshot/{id}")
}

fn fetched_ref(id: &str, what: &str) -> String {
    format!("refs/codehead/remote/{id}/{what}")
}

/// git ARGS in DIR, 0 hook, 0 prompt, the box's ssh options: stdout. Err: all its stderr lines
/// (a push names its rejection in the middle of them).
pub(crate) fn git(dir: &Path, args: &[&str], envs: &[(&str, &str)]) -> Result<String, String> {
    use std::ffi::OsStr;

    let ssh = crate::infra::ssh::git_ssh_command(None);
    let env: Vec<(&str, &OsStr)> = std::iter::once(("GIT_SSH_COMMAND", OsStr::new(&ssh)))
        .chain(envs.iter().map(|(key, value)| (*key, OsStr::new(*value))))
        .collect();
    let args = [&["-c", "core.hooksPath=/dev/null"], args].concat();
    let wait = crate::infra::git::GIT_MAX;

    // a stalled box (ssh up, its git hung) never blocks a sync for good
    let out = crate::infra::git::finished(dir, &args, &env, None, wait)?;

    if out.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
    }

    let stderr = String::from_utf8_lossy(&out.stderr);
    let lines: Vec<&str> = stderr.lines().map(str::trim).filter(|line| !line.is_empty()).collect();

    let said = match (out.timed_out, lines.is_empty()) {
        (true, _) => format!("0 answer in {} min", wait.as_secs() / 60),
        (false, true) => "failed".to_string(),
        (false, false) => lines.join(" · "),
    };

    Err(format!("git {}: {said}", args.get(2).unwrap_or(&"")))
}

/// The box's clone at CLONE, made when missing: a plain repo whose `origin` is itself (fed by
/// the relay under `refs/codehead/origin/`), pushes update a checked-out worktree. FORGE: the
/// real remote's URL, kept as `pushurl` for the owner's eyes only (0 token on the box).
pub(crate) fn init_clone(clone: &Path, forge: &str) -> Result<(), String> {
    if !clone.join(".git").exists() {
        std::fs::create_dir_all(clone).map_err(|error| format!("{}: {error}", clone.display()))?;
        git(clone, &["init", "-q"], &[])?;
    }

    let own = clone.display().to_string();
    let settings = [
        ("receive.denyCurrentBranch", "updateInstead"),
        ("remote.origin.url", own.as_str()),
        ("remote.origin.fetch", "+refs/codehead/origin/*:refs/remotes/origin/*"),
        ("remote.origin.pushurl", forge),
    ];

    for (key, value) in settings {
        if !value.is_empty() {
            git(clone, &["config", key, value], &[])?;
        }
    }

    Ok(())
}

/// BRANCH of LOCAL into the box's CLONE. The box ahead (its agents committed): 0 push, Ok.
pub(crate) fn push_branch(local: &Path, clone: &BoxClone, branch: &str) -> Result<(), String> {
    let spec = format!("refs/heads/{branch}:refs/heads/{branch}");

    match git(local, &["push", "-q", &clone.url, &spec], &clone.env()) {
        Ok(_) => Ok(()),
        Err(error)
            if error.contains("rejected") || error.contains("non-fast-forward") || error.contains("fetch first") =>
        {
            Ok(())
        }
        Err(error) => Err(error),
    }
}

/// The forge refs LOCAL knows of REMOTE (`refs/remotes/<remote>/*`, tags) into the box's CLONE,
/// under `refs/codehead/<remote>/`: a `git fetch` on the box reads them.
pub(crate) fn push_forge_refs(local: &Path, clone: &BoxClone, remote: &str) -> Result<(), String> {
    let heads = format!("+refs/remotes/{remote}/*:refs/codehead/{remote}/*");
    let args = ["push", "-q", "--force", &clone.url, &heads, "+refs/tags/*:refs/tags/*"];

    git(local, &args, &clone.env()).map(|_| ())
}

/// The thread's worktree WT of BRANCH in CLONE, made when missing.
pub(crate) fn add_worktree(clone: &Path, checkout: &Path, branch: &str) -> Result<(), String> {
    if checkout.join(".git").exists() {
        return Ok(());
    }

    let path = checkout.display().to_string();

    git(clone, &["worktree", "add", "-q", &path, branch], &[]).map(|_| ())
}

/// The tree of WT's files as they are (tracked + untracked, 0 ignored), through a temp index:
/// the worktree's own index stays.
pub(crate) fn files_tree(worktree: &Path) -> Result<String, String> {
    let index = git(
        worktree,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "codehead-mirror.index",
        ],
        &[],
    )?;
    let env = [("GIT_INDEX_FILE", index.as_str())];

    let head = git(worktree, &["rev-parse", "--verify", "--quiet", "HEAD"], &[]).is_ok();

    let reset: &[&str] = if head {
        &["read-tree", "HEAD"]
    } else {
        &["read-tree", "--empty"]
    };

    git(worktree, reset, &env)?;
    git(worktree, &["add", "-A"], &env)?;
    let tree = git(worktree, &["write-tree"], &env);
    let _ = std::fs::remove_file(&index);

    tree
}

/// The box's side of a mirror: WT's HEAD and a snapshot commit of its files (parent HEAD) at
/// `snapshot_ref(ID)`. (head, snapshot).
pub(crate) fn snapshot(checkout: &Path, id: &str) -> Result<(String, String), String> {
    let head = git(checkout, &["rev-parse", "HEAD"], &[])?;
    let tree = files_tree(checkout)?;
    let commit = git(
        checkout,
        &["commit-tree", &tree, "-p", &head, "-m", "codehead mirror"],
        &[
            ("GIT_AUTHOR_NAME", "codehead"),
            ("GIT_AUTHOR_EMAIL", "codehead@localhost"),
            ("GIT_COMMITTER_NAME", "codehead"),
            ("GIT_COMMITTER_EMAIL", "codehead@localhost"),
        ],
    )?;

    git(checkout, &["update-ref", &snapshot_ref(id), &commit], &[])?;

    Ok((head, commit))
}

/// Why a mirror did not run.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Held {
    /// The local worktree holds files the last mirror did not write: the owner's edits.
    LocalEdits,
    Failed(String),
}

/// The box's worktree (BRANCH in CLONE, its snapshot of thread ID) into the local worktree LOCAL:
/// the branch moves to the box's HEAD, the files become the snapshot's (uncommitted where the
/// box has them uncommitted). MIRRORED: the tree the last mirror wrote (None: 0 mirror yet,
/// the local HEAD's tree counts). The new mirrored tree.
pub(crate) fn mirror(
    local: &Path,
    clone: &BoxClone,
    branch: &str,
    id: &str,
    mirrored: Option<&str>,
) -> Result<String, Held> {
    let failed = Held::Failed;
    let head_ref = fetched_ref(id, "head");
    let snap_ref = fetched_ref(id, "snapshot");
    let heads = format!("+refs/heads/{branch}:{head_ref}");
    let snap = format!("+{}:{snap_ref}", snapshot_ref(id));

    git(
        local,
        &["fetch", "-q", "--no-tags", &clone.url, &heads, &snap],
        &clone.env(),
    )
    .map_err(failed)?;

    let now = files_tree(local).map_err(failed)?;

    let expected = match mirrored {
        Some(tree) => tree.to_string(),
        None => git(local, &["rev-parse", "HEAD^{tree}"], &[]).map_err(failed)?,
    };

    if now != expected {
        return Err(Held::LocalEdits);
    }

    let target = git(local, &["rev-parse", &format!("{snap_ref}^{{tree}}")], &[]).map_err(failed)?;

    if target == now && git(local, &["rev-parse", "HEAD"], &[]) == git(local, &["rev-parse", &head_ref], &[]) {
        return Ok(target);
    }

    // the index as the files are, then 1 move to the snapshot: a file the box removed goes
    // here too (untracked ones as well); the branch to the box's HEAD, its index unstaged
    git(local, &["read-tree", "--reset", &now], &[]).map_err(failed)?;
    git(local, &["read-tree", "-u", "--reset", &snap_ref], &[]).map_err(failed)?;
    git(local, &["reset", "-q", "--soft", &head_ref], &[]).map_err(failed)?;
    git(local, &["reset", "-q"], &[]).map_err(failed)?;

    Ok(target)
}
