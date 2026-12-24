//! Thread start: the work between the new-thread form's submit and the thread view, max. 20 ms.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::domain::threads;
use crate::engine::{self, store::Thread};
use crate::screens::start_screen::Target;

/// The git work of a start, before the thread exists.
pub(crate) struct Plan {
    /// The thread's dir.
    pub dir: PathBuf,
    /// The branch label (status line; main / master: the host pulls).
    pub label: String,
    /// `git switch` argv for the main checkout.
    pub prep: Option<Vec<String>>,
    /// The switch fails on conflicting local changes: `git stash`, then the switch again.
    pub stash: bool,
    /// A new linked worktree for this branch.
    pub worktree: Option<String>,
}

/// The plan of TARGET in REPO (HOME: the dir of a thread without a repo).
pub(crate) fn plan(repo: &Path, home: &Path, target: &Target) -> Plan {
    let mut plan = Plan {
        dir: repo.to_path_buf(),
        label: String::new(),
        prep: None,
        stash: false,
        worktree: None,
    };
    let repo_arg = repo.display().to_string();

    match target {
        Target::Checkout { branch, switch, stash } => {
            // git first: switch the main checkout (existing branch not checked out anywhere)
            match threads::checkouts(repo).get(branch) {
                Some(dir) => plan.dir = PathBuf::from(dir),
                None if *switch => {
                    plan.prep = Some(["git", "-C", &repo_arg, "switch", branch].map(String::from).to_vec());
                    plan.stash = *stash;
                }
                None => {}
            }

            plan.label.clone_from(branch);
        }
        Target::NewBranch(branch) => {
            plan.prep = Some(
                ["git", "-C", &repo_arg, "switch", "-c", branch]
                    .map(String::from)
                    .to_vec(),
            );
            plan.label.clone_from(branch);
        }
        Target::Branch(branch) => {
            plan.worktree = Some(branch.clone());
            plan.label.clone_from(branch);
        }
        Target::Worktree { path, branch } => {
            plan.dir = PathBuf::from(path);
            plan.label.clone_from(branch);
        }
        Target::Dir(dir) => {
            plan.dir = PathBuf::from(dir);
            plan.label = plan
                .dir
                .file_name()
                .map_or_default(|name| name.to_string_lossy().into_owned());
        }
        Target::InPlace => {
            plan.dir = home.to_path_buf();
            plan.label = home
                .file_name()
                .map_or_default(|name| name.to_string_lossy().into_owned());
        }
    }

    plan
}

/// The form's outcome: what to start, where.
pub(crate) struct Start<'a> {
    pub repo: &'a Path,
    pub target: &'a Target,
    pub message: &'a str,
    pub agents: &'a [String],
    /// (agent, sequence slug, start step) per agent with a sequence.
    pub sequences: &'a [(String, String, usize)],
    /// The owner wrote the title: the agents' `set_title` leaves it.
    pub title_set: bool,
    /// The owner's sandbox access of the thread (empty: the settings' defaults).
    pub access: &'a crate::domain::sandbox_access::Access,
    /// The owner's device (None: the settings' tier).
    pub device: Option<&'a crate::infra::sandbox::Tier>,
    /// The space of the thread: the repo's, resolved by the form (None: 0 space).
    pub space: Option<&'a str>,
}

/// Starts a thread along PLAN, HOST never waits. Err: 0 thread. Note: 0 host, the task waits as the prompt draft.
pub(crate) fn launch(
    start: &Start,
    plan: &Plan,
    host: impl FnOnce(&str) -> Result<(), String>,
) -> Result<(Thread, Option<String>), String> {
    prepare_target(start, plan)?;

    engine::trace("start: git ready");
    let title = start.message.lines().next().unwrap_or_default().to_string();
    let mut thread = Thread::new(&title, start.message, &plan.dir, start.agents.to_vec());

    thread.owner_choices.title_set = start.title_set;
    thread.access = start.access.clone();
    thread.space = start.space.map(str::to_string);

    // a thread on main in a checkout: the host pulls (ff only) before the 1st turn; agents get a note if that fails
    thread.pull = plan.worktree.is_none()
        && matches!(start.target, Target::Checkout { .. } | Target::Worktree { .. })
        && (plan.label == "main" || plan.label == "master");

    if let Some(branch) = &plan.worktree {
        // the host makes it (fetch, `worktree add`, local files, port, setup) before the 1st turn
        let path = threads::worktree_path(start.repo, branch);
        if path.exists() {
            return Err(format!("{} exists", path.display()));
        }

        thread.worktree_pending = Some(branch.clone());
        thread.branch = Some(branch.clone());
    } else if !plan.label.is_empty() && start.repo.join(".git").exists() {
        thread.branch = Some(threads::current_branch(&plan.dir)).filter(|branch| !branch.is_empty());
    }

    // each agent's start step (the 1st, else the owner's pick) goes to it with the task (the host's `prompt`)
    if !start.sequences.is_empty() {
        set_sequences(start, &mut thread);
    }

    // the tier before the 1st save: the host start then writes the record 0 times more
    thread.sandbox = match start.device {
        Some(tier) => engine::remote::tier_label_under(&thread, tier),
        None => engine::remote::tier_label(&thread),
    };

    thread.kickoff = true;
    thread.save_quick()?;
    engine::trace("start: thread saved");

    // the host sends the task when it starts; 0 host: the thread opens with the task as its prompt draft, never lost
    let note = match host(&thread.id) {
        Ok(()) => None,
        Err(error) => {
            // the owner sends the draft: 0 2nd copy from a host started later
            thread.kickoff = false;
            let _ = engine::store::update(&thread.id, |saved| saved.kickoff = false);

            crate::domain::drafts::save_prompt_draft(&thread.id, start.message);
            Some(format!(
                "task not sent: {} · the task waits in the prompt · ctrl+enter: send",
                error.lines().next().unwrap_or_default()
            ))
        }
    };

    engine::trace("start: host started");

    Ok((thread, note))
}

fn set_sequences(start: &Start<'_>, thread: &mut Thread) {
    let lib = engine::sequences::Library::load(Some(&thread.work_dir()));

    for (agent, slug, step) in start.sequences {
        if let Some(sequence) = lib.sequence(slug) {
            thread.set_sequence(
                agent,
                Some(engine::sequences::run::SequenceState::new(
                    sequence,
                    &lib,
                    *step,
                    engine::now_ms(),
                )),
            );
        }
    }
}

/// Branch name of a checkout target (stash message).
pub(crate) fn target_label(target: &Target) -> String {
    match target {
        Target::Checkout { branch, .. } => branch.clone(),
        _ => String::new(),
    }
}

/// The newest stash of REPO; "": none.
fn stash_top(repo: &str) -> String {
    Command::new("git")
        .args(["-C", repo, "rev-parse", "--quiet", "--verify", "refs/stash"])
        .stdin(Stdio::null())
        .output()
        .map_or_default(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn run(argv: &[String]) -> Result<(), String> {
    match Command::new(&argv[0])
        .args(&argv[1..])
        // git's own words, not a translation: `would be overwritten` below
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
    {
        Ok(output) if output.status.success() => Ok(()),
        Ok(output) => Err(format!(
            "{}: {}",
            argv.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )),
        Err(error) => Err(format!("{}: {error}", argv.join(" "))),
    }
}

fn prepare_target(start: &Start, plan: &Plan) -> Result<(), String> {
    let repo = start.repo.display().to_string();

    if let Some(argv) = &plan.prep {
        let mut res = run(argv);

        let blocked = res
            .as_ref()
            .is_err_and(|error: &String| error.contains("would be overwritten"));

        if blocked && plan.stash {
            res = switch_stashed(&repo, argv, target_label(start.target).as_ref());
        }

        res?;
    }

    Ok(())
}

/// ARGV with REPO's changes in a stash. It fails for another reason too: the changes go back.
fn switch_stashed(repo: &str, argv: &[String], label: &str) -> Result<(), String> {
    let before = stash_top(repo);
    let message = format!("codehead: before switch to {label}");
    let stash = [
        "git",
        "-C",
        repo,
        "stash",
        "push",
        "--include-untracked",
        "-m",
        &message,
    ]
    .map(String::from);

    run(&stash).and_then(|()| run(argv)).map_err(|mut error| {
        let pop = ["git", "-C", repo, "stash", "pop", "--index"].map(String::from);

        if stash_top(repo) != before && run(&pop).is_err() {
            error.push_str(" · your changes are in `git stash list`");
        }

        error
    })
}

#[cfg(test)]
#[path = "start_screen_start_tests.rs"]
mod tests;
