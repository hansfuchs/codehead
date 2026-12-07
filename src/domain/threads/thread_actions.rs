use super::{
    Command, Edit, Path, PathBuf, Stdio, Thread, Worktree, client, current_branch, repo_of_thread, repo_root, store,
};

/// Stop thread ID's host, end what it left, delete its records.
pub(crate) fn delete_thread(id: &str) -> bool {
    if client::alive(id) {
        let _ = client::send(id, &serde_json::json!({"op": "stop"}));
    }

    drop_leftovers(id);
    store::delete(id).is_ok()
}

/// What thread ID left outside its records: the processes of its agents (`setsid`, `nohup` ones
/// too: `CODEHEAD_THREAD` in their environment) end, its bench checkouts go. How many processes.
pub(crate) fn drop_leftovers(id: &str) -> usize {
    let left = crate::infra::process::of_thread(id);

    if !left.is_empty() {
        crate::infra::process::end_all(&left, std::time::Duration::from_secs(2));
    }

    super::drop_bench_checkouts(id);
    left.len()
}
/// Dir of worktree dirs on their way out (`drop_worktree`): their files go in the background.
pub(crate) fn trash_dir() -> PathBuf {
    crate::engine::data_dir().join("trash")
}
/// Delete the trash's dirs (left over ones too) in 1 `rm -rf` of its own process group: a
/// closed terminal or a quit UI never stops it.
pub(crate) fn empty_trash() {
    use std::os::unix::process::CommandExt;
    let Ok(rd) = std::fs::read_dir(trash_dir()) else { return };
    let dirs: Vec<PathBuf> = rd.flatten().map(|entry| entry.path()).collect();

    if dirs.is_empty() {
        return;
    }

    let child = Command::new("rm")
        .arg("-rf")
        .args(&dirs)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn();

    if let Ok(mut rm) = child {
        std::thread::spawn(move || rm.wait());
    }
}
/// The delete row of thread ID, from its record: its linked worktree (on disk), else its dir (in
/// place: delete keeps the dir; an archived thread: its branch stays).
pub(crate) fn row_of(id: &str) -> Option<Worktree> {
    let thread = store::load(id)?;
    let checkout = thread.worktree.clone().filter(|dir| Path::new(dir).is_dir());
    let lite = Thread {
        id: thread.id.clone(),
        title: thread.title.clone(),
        state: thread.state.clone(),
        dir: Some(thread.dir.clone()),
        worktree: thread.worktree.clone(),
        branch: thread.branch.clone(),
        repo: thread.repo.clone(),
        ..Default::default()
    };
    let repo = repo_of_thread(&lite);

    let branch = match &checkout {
        Some(dir) => thread
            .branch
            .clone()
            .filter(|branch| !branch.is_empty())
            .unwrap_or_else(|| {
                Some(current_branch(Path::new(dir)))
                    .filter(|branch| !branch.is_empty())
                    .unwrap_or_else(|| "(detached)".into())
            }),
        None => "in place".into(),
    };

    Some(Worktree {
        path: checkout.clone().unwrap_or_else(|| thread.dir.clone()),
        branch,
        linked: checkout.is_some(),
        thread: Some(lite),
        unpushed: 0,
        when: String::new(),
        repo,
    })
}
/// The owner's status of thread ID: STATE by hand, None: the derived one again. Ok: what changed.
pub(crate) fn mark(id: &str, state: Option<store::MarkState>) -> Result<String, String> {
    let at = crate::engine::now_ms();

    store::update(id, |record| {
        record.owner_choices.mark = state.map(|state| store::Mark { state, at });
    })?;

    Ok(match state {
        Some(store::MarkState::Open) => "marked open".into(),
        Some(store::MarkState::Shipped) => "marked shipped".into(),
        None => "mark removed".into(),
    })
}

/// Save edit E of thread ID. A live host: agents that leave / join go through it (their
/// sessions stop / start); else thread.json only. Another repo picked: the thread moves to a
/// new worktree of it first (`move_thread`; refused: 0 change saved). Ok: what changed.
pub(crate) fn edit(id: &str, edit: &Edit) -> Result<String, String> {
    let thread = store::load(id).ok_or_else(|| format!("no thread {id}"))?;
    let mut changes = edit_changes(&thread, edit);

    if edit.agents.is_empty() {
        return Err("1 agent at least".into());
    }

    let moved = match super::move_target(&thread, edit) {
        Some(repo) => {
            let title = changes.title.clone().unwrap_or_else(|| thread.title.clone());
            let title = title.lines().next().unwrap_or_default();

            // the label names the main checkout the thread moved to (a pick of a worktree too)
            changes.repo = Some(repo.display().to_string());
            Some(super::move_thread(&thread, &repo, title)?)
        }
        None => None,
    };

    let saved = apply_edit(&thread, edit, changes)?;

    Ok(match moved {
        Some(moved) if saved == "0 changes" => moved,
        Some(moved) => format!("{moved} · {saved}"),
        None => saved,
    })
}

struct AgentChanges {
    gone: Vec<String>,
    new: Vec<String>,
}

struct EditChanges {
    changed: Vec<&'static str>,
    title: Option<String>,
    projects: bool,
    repo: Option<String>,
    checkouts: Vec<store::Checkout>,
    agents: AgentChanges,
}

fn edit_changes(thread: &store::Thread, edit: &Edit) -> EditChanges {
    let mut changed: Vec<&'static str> = Vec::new();
    let title = edit.title.trim().to_string();
    let title_new = !title.is_empty() && title != thread.title.lines().next().unwrap_or_default();

    if title_new {
        changed.push("title");
    }

    let projects_new = match &edit.projects {
        Some(projects) => !thread.owner_choices.projects_set || *projects != thread.projects,
        None => thread.owner_choices.projects_set,
    };

    if projects_new {
        changed.push("projects");
    }

    let repo = edited_repo(thread, edit);

    if repo != thread.repo {
        changed.push("repo");
    }

    let keep: Vec<store::Checkout> = thread
        .checkouts
        .iter()
        .filter(|checkout| edit.checkouts.contains(&checkout.dir))
        .cloned()
        .collect();

    if keep.len() != thread.checkouts.len() {
        changed.push("linked repos");
    }

    if edit.access != thread.access {
        changed.push("sandbox access");
    }

    let gone: Vec<String> = thread
        .agents
        .iter()
        .filter(|agent| !edit.agents.contains(agent))
        .cloned()
        .collect();
    let new: Vec<String> = edit
        .agents
        .iter()
        .filter(|agent| !thread.agents.contains(agent))
        .cloned()
        .collect();

    EditChanges {
        changed,
        title: title_new.then_some(title),
        projects: projects_new,
        repo,
        checkouts: keep,
        agents: AgentChanges { gone, new },
    }
}

fn edited_repo(thread: &store::Thread, edit: &Edit) -> Option<String> {
    let derived = repo_root(Path::new(&thread.dir))
        .or_else(|| {
            thread
                .worktree
                .as_deref()
                .and_then(|worktree| repo_root(Path::new(worktree)))
        })
        .map(|root| root.display().to_string());

    // the pick of the repo of its dirs: 0 override
    edit.repo
        .clone()
        .filter(|repo| !repo.is_empty() && Some(repo) != derived.as_ref())
}

fn apply_edit(thread: &store::Thread, edit: &Edit, changes: EditChanges) -> Result<String, String> {
    let EditChanges {
        mut changed,
        title,
        projects,
        repo,
        checkouts,
        agents,
    } = changes;
    let live = client::alive(&thread.id);

    if live {
        for agent in &agents.gone {
            client::call(&thread.id, &serde_json::json!({"op": "leave", "agent": agent}))?;
        }

        for agent in &agents.new {
            client::call(&thread.id, &serde_json::json!({"op": "join", "agent": agent}))?;
        }
    }

    if !agents.gone.is_empty() || !agents.new.is_empty() || edit.agents != thread.agents {
        changed.push("agents");
    }

    store::update(&thread.id, |record| {
        if let Some(title) = &title {
            record.title.clone_from(title);
            record.owner_choices.title_set = true;
        }

        if projects {
            record.owner_choices.projects_set = edit.projects.is_some();

            set_project_choices(edit, record);
        }

        record.repo.clone_from(&repo);

        // a checkout added since the form opened (a move's old worktree) stays
        record
            .checkouts
            .retain(|checkout| checkouts.contains(checkout) || !thread.checkouts.contains(checkout));
        record.access.clone_from(&edit.access);

        // the order of E (lead first); a join of a live host added its agent already
        record.agents.clone_from(&edit.agents);
    })?;

    Ok(if changed.is_empty() {
        "0 changes".into()
    } else {
        format!("saved: {}", changed.join(", "))
    })
}

fn set_project_choices(edit: &Edit, record: &mut store::Thread) {
    if let Some(projects) = &edit.projects {
        record.projects.clone_from(projects);
    }
}
