//! The login of an agent on a thread of a space: the space's subscription of its harness, never
//! one of another space, never the default login in place of a missing one.

use crate::domain::spaces::Space;
use crate::engine::roster::Agent;

/// The account AGENT's harness signs in to on a thread in SPACE (None: the default login). 0
/// space: the agent's `account`, as before spaces. Err: the agent works in another space only,
/// or SPACE has 0 subscription of its harness.
pub(crate) fn login_for(agent: &Agent, space: Option<&Space>) -> Result<Option<String>, String> {
    let Some(space) = space else {
        return Ok(agent.account.clone());
    };

    resolve(agent, space, &crate::domain::spaces::all())
}

/// The account of a side job on HARNESS and ACCOUNT for a thread in SPACE: ACCOUNT when SPACE
/// holds it, else SPACE's 1st subscription of the harness. Err: 0 of the harness in SPACE.
pub(crate) fn in_space(harness: &str, account: Option<&str>, space: &Space) -> Result<Option<String>, String> {
    let agent = Agent {
        harness: harness.to_string(),
        account: account.map(str::to_string),
        space: Some(space.id.clone()),
        ..Agent::default()
    };

    resolve(&agent, space, &[])
}

/// AGENT may work on a thread of SPACE (`spaces::meet`): join, ⇄ replace, a sequence step, `send`.
/// Err: the rule, never another space's paths or threads.
pub(crate) fn reach(agent: &Agent, space: Option<&str>, spaces: &[Space]) -> Result<(), String> {
    let only = works_in(agent, spaces);
    if crate::domain::spaces::meet(only.as_deref(), space) {
        return Ok(());
    }

    Err(format!(
        "@{} works in space {} only: 0 agent of another space on this thread",
        agent.name,
        only.unwrap_or_default()
    ))
}

/// The active agents a thread of SPACE reaches (`reach`). 0 space: all.
pub(crate) fn reachable(space: Option<&str>) -> Vec<Agent> {
    let active = crate::engine::roster::active();

    if space.is_none() {
        return active;
    }

    let spaces = crate::domain::spaces::all();

    active
        .into_iter()
        .filter(|agent| reach(agent, space, &spaces).is_ok())
        .collect()
}

/// `login_for` on a thread in SPACE, with SPACES for the space of an agent from before spaces.
fn resolve(agent: &Agent, space: &Space, spaces: &[Space]) -> Result<Option<String>, String> {
    // a harness with 0 accounts (gemini, opencode): its own login, as before spaces
    let Some(provider) = super::provider(super::harness_of_key(&agent.harness)) else {
        return Ok(None);
    };
    if let Some(only) = works_in(agent, spaces).filter(|only| *only != space.id) {
        return Err(format!("{} works in {only} only", agent.name));
    }

    if let Some(account) = &agent.account
        && space.subscriptions.contains(&super::key(provider, Some(account)))
    {
        return Ok(Some(account.clone()));
    }

    let name = &space.name;
    let first = space
        .subscriptions
        .iter()
        .find(|key| super::harness_of_key(key) == provider)
        .ok_or_else(|| format!("0 {provider} subscription in space {name}: settings › spaces › {name}"))?;

    Ok(first.split_once('@').map(|(_, account)| account.to_string()))
}

/// The space AGENT works in only: its `space`, else (an agent from before spaces, on an account)
/// the space that holds `<harness>@<account>`. None: any space.
pub(crate) fn works_in(agent: &Agent, spaces: &[Space]) -> Option<String> {
    if agent.space.is_some() {
        return agent.space.clone();
    }

    let provider = super::provider(super::harness_of_key(&agent.harness))?;
    let key = super::key(provider, Some(agent.account.as_deref()?));

    spaces
        .iter()
        .find(|space| space.subscriptions.contains(&key))
        .map(|space| space.id.clone())
}

#[cfg(test)]
#[path = "accounts_space_login_tests.rs"]
mod tests;
