use super::{Changes, Op, Path, commits, file_diff, files_label, git, git_in, hunk_patch, patch, stash_items};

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
            Op::Continue => "rebase continued".into(),
            Op::Abort => "rebase aborted".into(),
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
/// The landed state OP should leave (C: the changes before it, NOW: the state before it). None: 0
/// guess (a step that keeps the state, a checkout on the default branch).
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
        Op::StageFiles(paths) => {
            let mut args = vec!["add", "-A", "--"];

            args.extend(paths.iter().map(String::as_str));
            git(dir, &args)
        }
        Op::UnstageFiles(paths) => {
            let mut args = vec!["restore", "--staged", "--"];

            args.extend(paths.iter().map(String::as_str));

            git(dir, &args).or_else(|_| {
                let mut args = vec!["rm", "--cached", "-q", "--"];

                args.extend(paths.iter().map(String::as_str));
                git(dir, &args)
            })
        }
        Op::StageLines(items) => stage_selected_lines(dir, items)?,
        Op::Stash { thread, rev, items } => stash_items(dir, thread, rev, items).map(|_| String::new()),
        // the note says more than the label (cascaded files, dropped commits)
        Op::Uncommit { thread, head, picks } => {
            return commits::uncommit(dir, picks, head, thread).map(|done| done.note());
        }
        Op::PushTo(oid) => commits::push_to(dir, oid),
        Op::Stage(path) => git(dir, &["add", "-A", "--", path]),
        Op::Unstage(path) => {
            git(dir, &["restore", "--staged", "--", path]).or_else(|_| git(dir, &["rm", "--cached", "-q", "--", path]))
        }
        // its note (hooks changed the index) says more than the label
        Op::Commit(msg) => {
            let note = super::commit_hooks::commit(dir, msg)?;

            return Ok(if note.is_empty() { op.label() } else { note });
        }
        Op::Push => git(dir, &["push", "-u", "origin", "HEAD"]),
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

            git(dir, &["-c", "core.editor=true", "rebase", base])
        }
        Op::Continue => git(dir, &["-c", "core.editor=true", "rebase", "--continue"]),
        Op::Abort => git(dir, &["rebase", "--abort"]),
        Op::StageHunk(path, line) | Op::UnstageHunk(path, line) => apply_hunk(dir, op, path, *line)?,
        Op::OpenPr(_) | Op::Merge => run_pull_request(dir, op)?,
    }
    .map(|_| op.label())
}

fn run_pull_request(dir: &Path, op: &Op) -> Result<Result<String, String>, String> {
    let evidence = match op {
        Op::OpenPr(evidence) => {
            git(dir, &["push", "-u", "origin", "HEAD"])?;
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
        let body = gh(&["pr", "view", "--json", "body", "-q", ".body"], None).unwrap_or_default();

        gh(
            &["pr", "edit", "--body-file", "-"],
            Some(&format!("{}\n\n{evidence}", body.trim_end())),
        )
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
