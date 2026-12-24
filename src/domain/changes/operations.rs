use std::sync::{Condvar, Mutex, PoisonError};

use super::commit_hooks::{Hook, step};
use super::{
    Changes, Op, Path, commits, file_diff, files_label, git, git_in, hooks_off, hunk_patch, merging, patch,
    stash_items, whole_text,
};

/// The git steps that run now, and their ends.
static RUNNING: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());

/// A git step runs as long as this lives.
pub(crate) struct Running;

pub(crate) fn running_step() -> Running {
    *RUNNING.0.lock().unwrap_or_else(PoisonError::into_inner) += 1;
    Running
}

impl Drop for Running {
    fn drop(&mut self) {
        *RUNNING.0.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        RUNNING.1.notify_all();
    }
}

/// Before the process ends: a git step cut in its middle leaves a half rebase, or lines in neither tree nor stash.
pub(crate) fn finish_steps(wait: impl FnOnce()) {
    let mut count = RUNNING.0.lock().unwrap_or_else(PoisonError::into_inner);

    if *count > 0 {
        wait();
    }

    while *count > 0 {
        count = RUNNING.1.wait(count).unwrap_or_else(PoisonError::into_inner);
    }
}

impl Changes {
    /// What `stopped` stopped: git's own word for it.
    pub(crate) fn stopped_step(&self) -> &'static str {
        if self.merging { "merge" } else { "rebase" }
    }
}

impl Op {
    /// The step pushes commits.
    pub(crate) fn pushes(&self) -> bool {
        matches!(self, Op::Push | Op::PushTo(_) | Op::OpenPr(_))
    }
    pub(crate) fn label(&self) -> String {
        match self {
            Op::Stage(path) => format!("staged {path}"),
            Op::Unstage(path) => format!("unstaged {path}"),
            Op::Commit(_) => "committed".into(),
            Op::Push => "pushed".into(),
            Op::Update(base) => format!("rebased on {base}"),
            Op::Continue => "continued".into(),
            Op::Abort => "aborted".into(),
            Op::StageHunk(path, line) => format!("staged the hunk at {path}:{line}"),
            Op::UnstageHunk(path, line) => format!("unstaged the hunk at {path}:{line}"),
            Op::OpenPr(_) => "pull request opened".into(),
            Op::Merge => "merge on green set".into(),
            Op::StageFiles(paths) => format!("staged {}", files_label(paths)),
            Op::UnstageFiles(paths) => format!("unstaged {}", files_label(paths)),
            Op::StageLines(items) => format!(
                "staged the selected lines of {}",
                files_label(&items.iter().map(|item| item.0.clone()).collect::<Vec<_>>())
            ),
            Op::Stash { items, .. } => format!(
                "stashed {}",
                files_label(&items.iter().map(|item| item.0.clone()).collect::<Vec<_>>())
            ),
            Op::Uncommit { picks, .. } => format!(
                "uncommitted {} commit{}",
                picks.len(),
                if picks.len() == 1 { "" } else { "s" }
            ),
            Op::PushTo(oid) => format!("pushed up to {}", &oid[..oid.len().min(7)]),
        }
    }
}
/// The landed state OP should leave (C: the changes before it, NOW: the state before it). None: 0 guess.
pub(crate) fn expected(
    op: &Op,
    changes: &Changes,
    now: Option<crate::domain::landed::Land>,
) -> Option<crate::domain::landed::Land> {
    use crate::domain::landed::Land;
    let task = !matches!(now, None | Some(Land::NoCode | Land::Main | Land::LocalBase(_)));

    match op {
        Op::Commit(_) if task && !changes.staged.is_empty() => {
            let left = changes
                .files
                .iter()
                .filter(|file| changes.staged.get(&file.path) != Some(&true))
                .count();

            Some(match (left, now) {
                (dirty, _) if dirty > 0 => Land::Dirty(dirty),
                (_, Some(Land::Unpushed(unpushed))) => Land::Unpushed(unpushed + 1),
                _ => Land::Unpushed(1),
            })
        }
        Op::Push | Op::OpenPr(_) if matches!(now, Some(Land::Unpushed(_))) => Some(Land::Unmerged),
        _ => None,
    }
}
/// Run OP in DIR: Ok(what happened) / Err(git's 1st error line).
pub(crate) fn run_op(dir: &Path, op: &Op) -> Result<String, String> {
    // a push: the checkout's push lock first (an agent's / shell mode's push runs: 0 push)
    let _lock = match (op.pushes(), crate::infra::pushlock::git_dir(dir, &[])) {
        (true, Some(git_dir)) => Some(
            crate::infra::pushlock::acquire_in(&git_dir, "you", std::process::id())
                .map_err(|busy| crate::infra::pushlock::busy_text(&busy))?,
        ),
        _ => None,
    };

    match op {
        Op::StageFiles(paths) => stage(dir, paths),
        Op::UnstageFiles(paths) => unstage(dir, paths),
        Op::StageLines(items) => stage_selected_lines(dir, items)?,
        Op::Stash { thread, rev, items } => stash_items(dir, thread, rev, items).map(|_| String::new()),
        // the note says more than the label (cascaded files, dropped commits)
        Op::Uncommit { thread, head, picks } => {
            return commits::uncommit(dir, picks, head, thread).map(|done| done.note());
        }
        Op::PushTo(oid) => commits::push_to(dir, oid),
        Op::Stage(path) => stage(dir, std::slice::from_ref(path)),
        Op::Unstage(path) => unstage(dir, std::slice::from_ref(path)),
        // its note (hooks changed the index) says more than the label
        Op::Commit(msg) => {
            let note = super::commit_hooks::commit(dir, msg)?;

            return Ok(if note.is_empty() { op.label() } else { note });
        }
        Op::Push => commits::push_head(dir),
        Op::Update(base) => {
            // `origin/main`: fetch origin first; a local branch: 0 fetch
            let remote = base.split_once('/').map_or_default(|(remote, _)| remote);

            if git(dir, &["remote"])
                .unwrap_or_default()
                .lines()
                .any(|name| name == remote)
            {
                git(dir, &["fetch", "-q", remote])?;
            }

            step(
                dir,
                Some(&Hook::new("pre-rebase", &[base])),
                &["-c", "core.editor=true", "rebase", base],
            )
        }
        Op::Continue | Op::Abort => finish_stopped(dir, op),
        Op::StageHunk(path, line) | Op::UnstageHunk(path, line) => apply_hunk(dir, op, path, *line)?,
        Op::OpenPr(_) | Op::Merge => run_pull_request(dir, op)?,
    }
    .map(|_| op.label())
}

fn with_paths(dir: &Path, command: &[&str], paths: &[String]) -> Result<String, String> {
    let mut args = command.to_vec();

    args.push("--");
    args.extend(paths.iter().map(String::as_str));
    git(dir, &args)
}

fn stage(dir: &Path, paths: &[String]) -> Result<String, String> {
    with_paths(dir, &["add", "-A"], &with_rename_sources(dir, paths, false))
}

fn unstage(dir: &Path, paths: &[String]) -> Result<String, String> {
    // 0 commit yet: 0 HEAD to restore from. With one, `rm --cached` would stage a delete.
    if git(dir, &["rev-parse", "--verify", "-q", "HEAD"]).is_err() {
        return with_paths(dir, &["rm", "--cached", "-q"], paths);
    }

    with_paths(dir, &["restore", "--staged"], &with_rename_sources(dir, paths, true))
}

/// PATHS and the old path of each renamed one: the view shows 1 file, git has 2 changes. STAGED: renames in the index.
fn with_rename_sources(dir: &Path, paths: &[String], staged: bool) -> Vec<String> {
    let mut args = vec!["diff-index", "-M", "--diff-filter=R", "--name-status", "-z"];

    if staged {
        args.push("--cached");
    }

    args.push("HEAD");

    let renames = git(dir, &args).unwrap_or_default();
    let mut fields = renames.split('\0');
    let mut all = paths.to_vec();

    while let (Some(_), Some(old), Some(new)) = (fields.next(), fields.next(), fields.next()) {
        let taken = paths.iter().any(|path| path == new) && !paths.iter().any(|path| path == old);

        // staged already (`git mv`): the old path is out of the index, `add` knows it no more
        if taken && (staged || git(dir, &["ls-files", "--error-unmatch", "--", old]).is_ok()) {
            all.push(old.to_string());
        }
    }

    all
}

/// OP (continue, abort) on what stopped in DIR: a merge or a rebase.
fn finish_stopped(dir: &Path, op: &Op) -> Result<String, String> {
    let what = if merging(dir) { "merge" } else { "rebase" };

    if *op == Op::Abort {
        return step(dir, None, &[what, "--abort"]);
    }

    // the agent can write the rest of the rebase, an `exec` line in it is a program
    if what == "rebase" && !hooks_off().is_empty() && todo_runs_programs(dir) {
        return Err("the rest of this rebase runs commands (exec): continue it in a terminal".into());
    }

    let hook = (what == "merge").then(|| Hook::new("pre-commit", &[]));

    step(dir, hook.as_ref(), &["-c", "core.editor=true", what, "--continue"])
}

fn todo_runs_programs(dir: &Path) -> bool {
    const TODO_MAX: u64 = 1024 * 1024;

    let state = git(
        dir,
        &["rev-parse", "--path-format=absolute", "--git-path", "rebase-merge"],
    )
    .unwrap_or_default();

    crate::infra::agent_files::read_capped(Path::new(state.trim()), "git-rebase-todo", TODO_MAX).is_some_and(|todo| {
        String::from_utf8_lossy(&todo)
            .lines()
            .any(|line| matches!(line.split_whitespace().next(), Some("exec" | "x")))
    })
}

fn run_pull_request(dir: &Path, op: &Op) -> Result<Result<String, String>, String> {
    let evidence = match op {
        Op::OpenPr(evidence) => {
            commits::push_head(dir)?;
            Some(evidence.as_str())
        }
        _ => None,
    };

    let args: &[&str] = if evidence.is_some() {
        &["pr", "create", "--fill"]
    } else {
        &["pr", "merge", "--squash", "--auto"]
    };

    let gh = |args: &[&str], input: Option<&str>| crate::infra::gh::in_dir(Some(dir), args, input);
    let created = gh(args, None);

    // the ledger and the ship gate's overrides go below the body `--fill` wrote
    if let (Ok(_), Some(evidence)) = (&created, evidence.filter(|evidence| !evidence.is_empty())) {
        // 0 body read: 0 edit, it would replace the text `--fill` wrote
        gh(&["pr", "view", "--json", "body", "-q", ".body"], None)
            .and_then(|body| {
                gh(
                    &["pr", "edit", "--body-file", "-"],
                    Some(&format!("{}\n\n{evidence}", body.trim_end())),
                )
            })
            .map_err(|error| format!("PR opened, evidence not added: {error}"))?;
    }

    Ok(created)
}

fn apply_hunk(dir: &Path, op: &Op, path: &str, line: u32) -> Result<Result<String, String>, String> {
    let unstage = matches!(op, Op::UnstageHunk(..));
    let hunk = hunk_patch(dir, path, line, unstage)?;

    let args: &[&str] = if unstage {
        &["apply", "--cached", "--unidiff-zero", "-R", "-"]
    } else {
        &["apply", "--cached", "--unidiff-zero", "-"]
    };

    Ok(git_in(dir, args, &hunk).map(|_| String::new()))
}

fn stage_selected_lines(dir: &Path, items: &Vec<(String, patch::Pick)>) -> Result<Result<String, String>, String> {
    let mut count = 0;

    for (path, pick) in items {
        let diff = file_diff(dir, None, path)?;

        if let Some(forward_patch) = patch::pick(&diff, pick, patch::Dir::Forward) {
            let forward_patch = whole_text(path, forward_patch)?;

            git_in(dir, &["apply", "--cached", "-"], &forward_patch).map_err(|error| format!("{path}: {error}"))?;
            count += 1;
        }
    }

    Ok(if count == 0 {
        Err("0 unstaged changes in the selected lines".into())
    } else {
        Ok(String::new())
    })
}
