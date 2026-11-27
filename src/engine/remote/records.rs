//! 1 thread, 2 records: the box's `thread.json` (its host writes sessions, flows, setup state)
//! and the local one (the owner's view: local paths, title, access). Each field has 1 owner.

use serde_json::{Value, json};

use crate::engine::store::Thread;

/// The record the box's host starts from: LOCAL with the box's paths (WORKTREE in CLONE), 0
/// local checkout, 0 remote (the box's host runs the harnesses itself), PORT the box's.
pub(crate) fn for_box(local: &Thread, worktree: &str, clone: &str, port: Option<u16>) -> Thread {
    let mut thread = local.clone();

    thread.dir = worktree.to_string();
    thread.worktree = Some(worktree.to_string());
    thread.repo = Some(clone.to_string());
    thread.checkouts = Vec::new();
    thread.checkouts_pruned = true;
    thread.remote = None;
    thread.sandbox = None;
    thread.setup_image = None;
    thread.worktree_pending = None;
    thread.pull = false;
    thread.port = port;

    thread
}

/// The fields the owner sets here: they go to the box (`codehead remote set`).
pub(crate) fn owner_fields(thread: &Thread) -> Value {
    json!({
        "title": thread.title,
        "access": thread.access,
        "projects": thread.projects,
        "title_set": thread.owner_choices.title_set,
        "projects_set": thread.owner_choices.projects_set,
        "state": thread.state,
    })
}

/// FIELDS (`owner_fields`) into the box's THREAD.
pub(crate) fn apply_owner_fields(thread: &mut Thread, fields: &Value) {
    if let Some(title) = fields["title"].as_str() {
        thread.title = title.to_string();
    }

    if let Ok(access) = serde_json::from_value(fields["access"].clone()) {
        thread.access = access;
    }

    if let Ok(projects) = serde_json::from_value(fields["projects"].clone()) {
        thread.projects = projects;
    }

    if let Some(state) = fields["state"].as_str() {
        thread.state = state.to_string();
    }

    thread.owner_choices.title_set = fields["title_set"].as_bool().unwrap_or(thread.owner_choices.title_set);
    thread.owner_choices.projects_set = fields["projects_set"]
        .as_bool()
        .unwrap_or(thread.owner_choices.projects_set);
}

/// The local record after the box's record `from_box` came: the box's host owns the sessions,
/// agents, flows, setup and kickoff state; LOCAL keeps its paths, its remote, its lineage and
/// the owner's fields. The title: the box's when the owner set 0 title (an agent's `set_title`
/// runs on the box).
pub(crate) fn merged(local: &Thread, from_box: &Thread) -> Thread {
    let mut thread = from_box.clone();

    thread.id.clone_from(&local.id);
    thread.dir.clone_from(&local.dir);
    thread.worktree.clone_from(&local.worktree);
    thread.branch.clone_from(&local.branch);
    thread.repo.clone_from(&local.repo);
    thread.port = local.port;
    thread.checkouts.clone_from(&local.checkouts);
    thread.checkouts_pruned = local.checkouts_pruned;
    thread.remote.clone_from(&local.remote);
    thread.sandbox.clone_from(&local.sandbox);
    thread.setup_image.clone_from(&local.setup_image);
    thread.worktree_pending.clone_from(&local.worktree_pending);
    thread.access.clone_from(&local.access);
    thread.state.clone_from(&local.state);
    thread.parent.clone_from(&local.parent);
    thread.relation.clone_from(&local.relation);
    thread.chain.clone_from(&local.chain);
    thread.of.clone_from(&local.of);
    thread.owner_choices.clone_from(&local.owner_choices);

    if local.owner_choices.title_set {
        thread.title.clone_from(&local.title);
    }

    if local.owner_choices.projects_set {
        thread.projects.clone_from(&local.projects);
    }

    thread
}
