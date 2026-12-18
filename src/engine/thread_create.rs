//! MCP `thread_create`: an agent writes a new thread as a kept draft of the new tab. The owner
//! starts it (view drafts → load → ctrl+enter), so 0 thread starts without the owner and the
//! owner sets its repo access. The draft carries the agent's thread as context.

use serde_json::Value;

use crate::domain::drafts::{self, Draft};
use crate::engine::store::Thread;

/// The `where` choices: the tool's word → the new tab's where row (its debug text).
const WHERES: [(&str, &str); 2] = [("worktree", "NewWorktree"), ("current", "Current")];

/// The draft ARGS of AGENT on THREAD ask for. KNOWN: the names of the active agents.
pub(crate) fn draft(thread: &Thread, agent: &str, args: &Value, known: &[String]) -> Result<Draft, String> {
    let text = |key: &str| args[key].as_str().unwrap_or_default().trim().to_string();
    let (title, prompt) = (text("title"), text("message"));
    if prompt.is_empty() {
        return Err("thread_create: `message` required".into());
    }

    let picks: Vec<String> = args["agents"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(String::from)
        .collect();
    if let Some(unknown) = picks.iter().find(|pick| !known.contains(pick)) {
        return Err(format!("thread_create: unknown agent `{unknown}`"));
    }

    let word = args["where"].as_str().unwrap_or("worktree");
    let Some((_, place_choice)) = WHERES.iter().find(|(name, _)| *name == word) else {
        return Err(format!("thread_create: unknown where `{word}` (worktree, current)"));
    };

    let repo = crate::domain::threads::repo_of_thread_store(thread);
    let place = repo
        .as_ref()
        .and_then(|repo| repo.file_name().map(|name| name.to_string_lossy().into_owned()))
        .unwrap_or_default();

    Ok(Draft {
        id: drafts::new_id(),
        place,
        repo: repo.map_or_default(|repo| repo.display().to_string()),
        title,
        prompt,
        picks,
        place_choice: (*place_choice).to_string(),
        checkout: true,
        carry: vec![(Some(thread.id.clone()), String::new(), thread.title.clone())],
        kept: true,
        author: agent.to_string(),
        access: thread.access.clone(),
        ..Draft::default()
    })
}

/// Spaces exist and THREAD's repo is in 0 of SPACES: refused, a repo in 0 space reaches both
/// sides. 0 spaces: Ok.
pub(crate) fn in_a_space(thread: &Thread, spaces: &[crate::domain::spaces::Space]) -> Result<(), String> {
    let repo = crate::domain::threads::repo_of_thread_store(thread).unwrap_or_else(|| thread.work_dir());
    if spaces.is_empty() || crate::domain::spaces::of_dir(spaces, &repo).is_some() {
        return Ok(());
    }

    let name = repo
        .file_name()
        .map_or_default(|name| name.to_string_lossy().into_owned());

    Err(format!(
        "thread_create refused: {name} is in 0 space: owner adds it in settings › spaces"
    ))
}

/// `thread_create` of AGENT on THREAD: the draft saved, the reply for the agent. Its agents:
/// those the thread's space reaches.
pub(crate) fn create(thread: &str, agent: &str, args: &Value) -> Result<String, String> {
    let loaded = super::store::load(thread).ok_or("0 thread")?;

    in_a_space(&loaded, &crate::domain::spaces::all())?;

    let known: Vec<String> = crate::engine::accounts::reachable(loaded.space.as_deref())
        .into_iter()
        .map(|member| member.name)
        .collect();
    let draft = draft(&loaded, agent, args, &known)?;

    drafts::save(&drafts::dir(), &draft)?;

    Ok(format!(
        "draft saved: {}. 0 thread started: the owner starts it (new tab → view drafts). Tell the owner.",
        draft.name()
    ))
}

#[cfg(test)]
#[path = "thread_create_tests.rs"]
mod tests;
