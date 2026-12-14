//! What the rows show beyond the file: each subscription's login, plan, state and usage, the
//! agents of a space, its color.

use std::path::Path;

use crate::domain::spaces::Space;
use crate::engine::accounts;
use crate::engine::roster::Agent;

pub(crate) use crate::ui::space_filter::color;

/// 1 subscription of a space as its row shows it. Empty: `-`.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SubLine {
    pub(crate) key: String,
    pub(crate) email: String,
    pub(crate) plan: String,
    pub(crate) state: String,
    pub(crate) five_hour: String,
    pub(crate) seven_day: String,
}

/// The subscriptions of SPACE: their files read once (page open, a key added).
pub(super) fn sub_lines(space: &Space) -> Vec<SubLine> {
    if space.subscriptions.is_empty() {
        return Vec::new();
    }

    let windows = crate::engine::limits::read();

    let usage = |key: &str, label: &str| {
        windows
            .iter()
            .find(|window| window.harness == key && window.label == label)
            .map_or_default(|window| format!("{:.0}%", window.pct))
    };

    space
        .subscriptions
        .iter()
        .map(|key| {
            let identity = accounts::identity(key, &space.id).unwrap_or_default();

            SubLine {
                key: key.clone(),
                email: identity.email,
                plan: identity.plan,
                state: state(key).to_string(),
                five_hour: usage(key, "five_hour"),
                seven_day: usage(key, "seven_day"),
            }
        })
        .collect()
}

/// The login state of subscription KEY, from its files.
fn state(key: &str) -> &'static str {
    let Some((harness, name)) = key.split_once('@') else {
        return "default login";
    };

    match accounts::provider(harness) {
        None => "0 such harness",
        Some(provider) if !accounts::signed_in(provider, name) => "0 login",
        Some("claude") if crate::engine::logins::store::expired(key) => "expired",
        Some("claude") if crate::engine::logins::store::due(key) => "renew soon",
        Some(_) => "signed in",
    }
}

/// The subscriptions of this machine that 0 of SPACES holds: the default logins (`claude`,
/// `codex`) with their files, then the accounts. Only for the machine's spaces dir: spaces in
/// DIR elsewhere (a test's) get 0.
pub(crate) fn free_subscriptions(dir: &Path, spaces: &[Space]) -> Vec<String> {
    if dir != crate::domain::spaces::dir() {
        return Vec::new();
    }

    let home = crate::infra::config::home();
    let defaults = [
        ("claude", home.join(".claude").is_dir()),
        ("codex", home.join(".codex").join("auth.json").is_file()),
    ];

    defaults
        .into_iter()
        .filter(|(_, there)| *there)
        .map(|(key, _)| key.to_string())
        .chain(crate::domain::spaces::accounts())
        .filter(|key| !spaces.iter().any(|space| space.subscriptions.contains(key)))
        .collect()
}

/// The agents of space ID: the names that work there only, the count that works in any space.
pub(super) fn agents_of(id: &str, agents: &[Agent], spaces: &[Space]) -> (Vec<String>, usize) {
    let mut only = Vec::new();
    let mut any = 0;

    for agent in agents {
        match accounts::works_in(agent, spaces) {
            Some(space) if space == id => only.push(agent.name.clone()),
            Some(_) => {}
            None => any += 1,
        }
    }

    (only, any)
}

/// NAMES in WIDTH columns, 2 blanks apart: the ones past it as `+N`.
pub(super) fn fit(names: &[String], width: usize) -> String {
    let mut shown = String::new();

    for (i, name) in names.iter().enumerate() {
        let rest = names.len() - i - 1;
        let more = if rest > 0 { format!("  +{rest}") } else { String::new() };

        let next = if shown.is_empty() {
            name.clone()
        } else {
            format!("{shown}  {name}")
        };
        if next.chars().count() + more.chars().count() > width {
            return with_hidden(&shown, names.len() - i);
        }

        shown = next;
    }

    shown
}

/// SHOWN, then `+HIDDEN`: the names that did not fit.
fn with_hidden(shown: &str, hidden: usize) -> String {
    if shown.is_empty() {
        return format!("+{hidden}");
    }

    format!("{shown}  +{hidden}")
}
