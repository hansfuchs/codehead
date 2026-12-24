use super::{
    Changes, EMPTY_TREE, FileDiff, HashSet, Kind, MAX_UNTRACKED, Path, PathBuf, Pr, commits, order, parse, untracked,
    z_paths,
};
use crate::infra::git::OWN_DIFF;
use crate::infra::stray_paths;

pub(crate) fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    // a remote thread: its box's worktree is the truth, the local one a mirror
    if let Some(reply) = crate::engine::remote::git_through_host(dir, args) {
        return reply;
    }

    let args = [&OWN_FORM, hooks_off(), args].concat();

    crate::infra::git::run(dir, &args, None, None)
}

/// Before each subcommand: a path is a path (`a[1].txt` is no pattern), and the output has 1 form.
pub(crate) const OWN_FORM: [&str; 5] = [
    "--literal-pathspecs",
    "-c",
    "core.quotePath=false",
    "-c",
    "log.showSignature=false",
];

/// 0 hook of the repo with the sandbox on: the agent wrote it (`post-index-change` runs on a plain `add`).
pub(crate) fn hooks_off() -> &'static [&'static str] {
    if crate::infra::config::sandbox().tier == "off" {
        &[]
    } else {
        &["-c", "core.hooksPath=/dev/null"]
    }
}

/// DIR's branch, by its full ref: `--abbrev-ref` answers `heads/x` when a tag has the name too. None: detached HEAD.
pub(crate) fn branch(dir: &Path) -> Option<String> {
    let full = git(dir, &["symbolic-ref", "-q", "HEAD"]).ok()?;

    full.trim().strip_prefix("refs/heads/").map(String::from)
}

/// The merge-base with the remote's default branch, and its label. On that branch or 0 remote: HEAD.
pub(crate) fn base(dir: &Path) -> (String, String) {
    let head = || ("HEAD".to_string(), "HEAD".to_string());

    let def = git(dir, &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"])
        .ok()
        .map(|text| text.trim().to_string())
        .filter(|name| !name.is_empty())
        .or_else(|| {
            ["origin/main", "origin/master"]
                .into_iter()
                .find(|candidate| git(dir, &["rev-parse", "--verify", "--quiet", candidate]).is_ok())
                .map(String::from)
        });
    let Some(def) = def else { return head() };
    if branch(dir).is_some_and(|branch| def.split_once('/').is_some_and(|(_, name)| name == branch)) {
        return head();
    }

    match git(dir, &["merge-base", "HEAD", &def]) {
        Ok(mb) if !mb.trim().is_empty() => (mb.trim().to_string(), def),
        _ => head(),
    }
}
/// A rebase / merge of DIR stopped (its state dir or `MERGE_HEAD` exists).
pub(crate) fn stopped(dir: &Path) -> bool {
    rebasing(dir) || in_state(dir, "MERGE_HEAD")
}

/// What stopped is a merge, 0 rebase: `git rebase --continue` / `--abort` do nothing for it.
pub(crate) fn merging(dir: &Path) -> bool {
    in_state(dir, "MERGE_HEAD") && !rebasing(dir)
}

fn rebasing(dir: &Path) -> bool {
    in_state(dir, "rebase-merge") || in_state(dir, "rebase-apply")
}

fn in_state(dir: &Path, state: &str) -> bool {
    git(dir, &["rev-parse", "--git-path", state]).is_ok_and(|output| state_exists(dir, PathBuf::from(output.trim())))
}

fn state_exists(dir: &Path, state_path: PathBuf) -> bool {
    if state_path.is_absolute() {
        state_path.exists()
    } else {
        dir.join(state_path).exists()
    }
}
/// The uncommitted changes of DIR against HEAD; the base, ahead / behind and the commits as for the branch.
#[cfg(test)]
pub(crate) fn load(dir: &Path) -> Result<Changes, String> {
    load_from(dir, false)
}
/// ALL: the branch's changes against its merge-base, else the uncommitted ones (against HEAD).
pub(crate) fn load_from(dir: &Path, all: bool) -> Result<Changes, String> {
    git(dir, &["rev-parse", "--is-inside-work-tree"]).map_err(|_| "not a git worktree".to_string())?;
    let (mb, label) = base(dir);

    // an unborn branch (0 commits): against the empty tree
    let head = if git(dir, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok() {
        "HEAD".to_string()
    } else {
        EMPTY_TREE.to_string()
    };

    let rev = if all { mb.clone() } else { head };

    // plumbing: `git diff` writes the index even with --no-optional-locks, the watcher sees it: 1 more read per read
    let mut args = vec!["diff-index", "-p", "-M", "-U3"];

    args.extend(OWN_DIFF);
    args.push(&rev);

    let diff = git(dir, &args)?;
    let mut files = parse(&diff);
    let fresh = add_untracked(dir, &mut files);

    order(&mut files);

    // staged: in the index diff; a part: also in the worktree diff
    let cached = z_paths(&git(dir, &["diff", "--cached", "--name-only", "-z"]).unwrap_or_default());
    let unstaged = numstat_paths(&git(dir, &["diff-files", "--numstat", "-z"]).unwrap_or_default());
    let staged = cached
        .into_iter()
        .map(|path| (path.clone(), !unstaged.contains(&path)))
        .collect();
    let stopped = stopped(dir)
        .then(|| z_paths(&git(dir, &["diff-files", "--name-only", "--diff-filter=U", "-z"]).unwrap_or_default()));

    let (ahead, behind) = if label == "HEAD" {
        (0, 0)
    } else {
        let lr = git(
            dir,
            &["rev-list", "--left-right", "--count", &format!("HEAD...{label}")],
        )
        .unwrap_or_default();
        let mut it = lr.split_whitespace().map(|count| count.parse::<usize>().unwrap_or(0));

        (it.next().unwrap_or(0), it.next().unwrap_or(0))
    };

    let commits = commits::list(dir, &mb);
    let git_dir = crate::infra::pushlock::git_dir(dir, &[]);

    Ok(Changes {
        base: label,
        rev,
        untracked: fresh,
        files,
        staged,
        merging: stopped.is_some() && merging(dir),
        stopped,
        ahead,
        behind,
        commits,
        committed: Vec::new(),
        git_dir,
    })
}
/// The untracked files of DIR into FILES, without nested repos, temp files and a sandbox's empty mount points.
fn add_untracked(dir: &Path, files: &mut Vec<FileDiff>) -> HashSet<String> {
    let others = git(dir, &["ls-files", "--others", "--exclude-standard", "-z"]).unwrap_or_default();
    let mut fresh = HashSet::new();

    let paths = others
        .split('\0')
        .filter(|path| !path.is_empty())
        .filter(|path| !stray_paths::transient(path) && !stray_paths::nested_repository(dir, path))
        .filter(|path| !stray_paths::sandbox_mount(dir, path))
        .take(MAX_UNTRACKED);

    for path in paths {
        files.push(untracked(dir, path));
        fresh.insert(path.to_string());
    }

    fresh
}
/// Paths of `git diff-files --numstat -z`. Numstat compares contents: a new stat with the same text is not in it.
pub(crate) fn numstat_paths(text: &str) -> HashSet<String> {
    text.split('\0')
        .filter_map(|entry| entry.splitn(3, '\t').nth(2))
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect()
}
/// The pull request of DIR's branch (gh pr view). None: 0 PR, 0 gh.
pub(crate) fn pr_state(dir: &Path) -> Option<Pr> {
    let out = crate::infra::gh::in_dir(
        Some(dir),
        &["pr", "view", "--json", "number,url,state,statusCheckRollup"],
        None,
    )
    .ok()?;
    let value: serde_json::Value = serde_json::from_str(&out).ok()?;

    parse_pr(&value)
}
pub(crate) fn parse_pr(value: &serde_json::Value) -> Option<Pr> {
    let mut pr = Pr {
        number: value["number"].as_u64()?,
        url: value["url"].as_str().unwrap_or_default().into(),
        state: value["state"].as_str().unwrap_or_default().into(),
        ..Default::default()
    };

    for check in value["statusCheckRollup"].as_array().into_iter().flatten() {
        // check runs: status + conclusion; status contexts: state
        let verdict = check["conclusion"]
            .as_str()
            .filter(|conclusion| !conclusion.is_empty())
            .or_else(|| check["state"].as_str())
            .unwrap_or_default()
            .to_ascii_uppercase();

        match verdict.as_str() {
            "SUCCESS" | "NEUTRAL" | "SKIPPED" => pr.pass += 1,
            "FAILURE" | "ERROR" | "TIMED_OUT" | "CANCELLED" | "ACTION_REQUIRED" | "STARTUP_FAILURE" => pr.fail += 1,
            _ => pr.pending += 1,
        }
    }

    Some(pr)
}
/// The failed CI log of DIR's branch (the latest failed run, last 150 lines) as a message for the lead.
pub(crate) fn ci_fix_message(dir: &Path) -> Result<String, String> {
    let gh = |args: &[&str]| crate::infra::gh::in_dir(Some(dir), args, None);

    let branch = branch(dir).ok_or("detached HEAD: 0 branch, 0 CI runs")?;
    let runs: serde_json::Value = serde_json::from_str(&gh(&[
        "run",
        "list",
        "--branch",
        &branch,
        "--limit",
        "10",
        "--json",
        "databaseId,conclusion,name,url",
    ])?)
    .map_err(|error| error.to_string())?;
    let run = runs
        .as_array()
        .into_iter()
        .flatten()
        .find(|run| run["conclusion"] == "failure")
        .ok_or("0 failed CI runs on this branch")?;
    let id = run["databaseId"].as_u64().ok_or("0 run id")?.to_string();
    let log = gh(&["run", "view", &id, "--log-failed"])?;
    let lines: Vec<&str> = log.lines().collect();
    let tail = lines[lines.len().saturating_sub(150)..].join("\n");

    Ok(format!(
        "CI failed on this branch: {} ({}). Find the cause, fix it, run the check locally if you can, commit and push. The failed log (last 150 lines):\n\n```text\n{tail}\n```",
        run["name"].as_str().unwrap_or("run"),
        run["url"].as_str().unwrap_or_default()
    ))
}
/// The -U0 patch of the hunk of PATH that holds new-side LINE. CACHED: from index vs HEAD, to unstage.
pub(crate) fn hunk_patch(dir: &Path, path: &str, line: u32, cached: bool) -> Result<String, String> {
    let diff = |options: &[&str]| {
        let mut args = vec!["diff", "-U0"];

        args.extend(OWN_DIFF);
        args.extend(options);
        args.extend(["--", path]);
        git(dir, &args)
    };

    // the view counts worktree lines, the staged diff index lines
    let picked = if cached {
        pick_hunk(&diff(&["--cached"])?, index_line(&diff(&[])?, line))
    } else {
        pick_hunk(&diff(&[])?, line)
    };

    let hunk =
        picked.ok_or_else(|| format!("0 {} hunk at {path}:{line}", if cached { "staged" } else { "unstaged" }))?;

    super::whole_text(path, hunk)
}

/// The index line of worktree LINE, through UNSTAGED (the file's -U0 diff from the index to the worktree).
pub(crate) fn index_line(unstaged: &str, line: u32) -> u32 {
    let files = parse(unstaged);
    let mut shift = 0i64;

    for hunk in files.iter().flat_map(|file| &file.hunks) {
        let adds = hunk.lines.iter().filter(|line| line.kind == Kind::Add).count() as u32;
        let dels = hunk.lines.len() as u32 - adds;

        // 0 lines added: `new` is the line before the removed ones
        let end = hunk.new + adds.max(1);

        if line < hunk.new || (adds == 0 && line == hunk.new) {
            break;
        }

        if adds > 0 && line < end {
            return hunk.old.max(1);
        }

        shift += i64::from(dels) - i64::from(adds);
    }

    (i64::from(line) + shift).max(1) as u32
}
/// Header + the hunk of DIFF (1 file, -U0) whose new side holds LINE (a removal: the line after it).
pub(crate) fn pick_hunk(diff: &str, line: u32) -> Option<String> {
    let mut head = String::new();
    let mut hunks: Vec<(u32, u32, String)> = Vec::new();

    // never `lines()`: it drops the `\r` of a CRLF file, and the patch fits nowhere
    for diff_line in diff.split_terminator('\n') {
        if let Some(header) = diff_line.strip_prefix("@@ ") {
            let new = header.split(' ').find(|range| range.starts_with('+'))?;
            let mut it = new[1..].split(',');
            let start: u32 = it.next()?.parse().ok()?;
            let count: u32 = it.next().and_then(|text| text.parse().ok()).unwrap_or(1);

            hunks.push((start, count, format!("{diff_line}\n")));
        } else if let Some(hunk) = hunks.last_mut() {
            hunk.2.push_str(diff_line);
            hunk.2.push('\n');
        } else {
            head.push_str(diff_line);
            head.push('\n');
        }
    }

    let hit = hunks.into_iter().find(|(start, count, _)| {
        if *count == 0 {
            line == *start || line == *start + 1
        } else {
            line >= *start && line < start + count
        }
    })?;

    Some(head + &hit.2)
}
