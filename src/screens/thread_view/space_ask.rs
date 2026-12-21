//! A spawn refused for 0 subscription of its harness in the thread's space: the chat asks the
//! owner for 1, a subscription of this machine no other space holds, or `+ sign in` (a new
//! account named after the space). The answer goes into the space's file; the owner sends again.

use super::{View, json};
use crate::domain::spaces::Space;

/// The option that signs a new account in.
const SIGN_IN: &str = "+sign-in";

impl View {
    /// ERROR of a send / join: 0 subscription in the thread's space → the ask, with ACCOUNTS
    /// (`claude@work`) of this machine. True: the ask is open.
    pub(super) fn ask_subscription(&mut self, error: &str, accounts: &[String]) -> bool {
        let Some(provider) = refused_provider(error) else {
            return false;
        };

        let Some(space) = self.agents.space.clone() else {
            return false;
        };

        self.agents.space_ask = Some(subscription_ask(provider, &space, &self.agents.spaces, accounts));
        self.sync_sequence_ask();
        true
    }

    /// ANSWER of the subscription ask: the picked subscription joins the space, or `+ sign in`
    /// joins `<provider>@<space>` and runs the sign-in in the terminal.
    pub(super) fn answer_space_ask(&mut self, answer: &serde_json::Value) {
        let Some(ask) = self.agents.space_ask.take() else {
            return;
        };

        self.sync_sequence_ask();

        let provider = ask.input["provider"].as_str().unwrap_or_default().to_string();
        let space = ask.input["space"].as_str().unwrap_or_default().to_string();
        let option = answer["option"].as_str().unwrap_or_default();
        let sign_in = option == SIGN_IN;

        let key = if sign_in {
            crate::engine::accounts::key(&provider, Some(&space))
        } else {
            option.to_string()
        };
        if let Err(error) = crate::domain::spaces::file::add_subscription(&crate::domain::spaces::dir(), &space, &key) {
            return self.toast(format!("✕ subscription · {error}"));
        }

        if let Some(found) = self.agents.spaces.iter_mut().find(|found| found.id == space) {
            found.subscriptions.push(key.clone());
        }

        if sign_in {
            let exe = std::env::current_exe().map_or_else(|_| "codehead".into(), std::ffi::OsString::from);

            self.panes.outside = Some(vec![
                exe,
                "account".into(),
                "add".into(),
                provider.into(),
                space.clone().into(),
            ]);
        }

        self.toast(format!("{key} added to {space} · send again"));
    }
}

/// The provider of a spawn refused for 0 subscription in a space (`0 claude subscription in
/// space work: …`). None: another error.
fn refused_provider(error: &str) -> Option<&'static str> {
    let (before, _) = error.split_once(" subscription in space ")?;
    let word = before.rsplit(' ').next()?;

    crate::engine::accounts::PROVIDERS
        .iter()
        .find(|provider| **provider == word)
        .copied()
}

/// The ask of 0 PROVIDER subscription in SPACE (an id of SPACES): 1 option per subscription of
/// ACCOUNTS 0 space holds, then `+ sign in`.
fn subscription_ask(provider: &str, space: &str, spaces: &[Space], accounts: &[String]) -> crate::domain::chat::Ask {
    let name = spaces
        .iter()
        .find(|known| known.id == space)
        .map_or(space, |known| known.name.as_str());
    let held = |key: &String| spaces.iter().any(|known| known.subscriptions.contains(key));

    let mut options: Vec<serde_json::Value> = accounts
        .iter()
        .filter(|key| crate::engine::accounts::harness_of_key(key) == provider && !held(key))
        .map(|key| json!({"id": key, "name": format!("add {}", crate::engine::accounts::label(key)), "kind": "space"}))
        .collect();

    options.push(json!({"id": SIGN_IN, "name": format!("+ sign in {provider} for {name}"), "kind": "space"}));

    crate::domain::chat::Ask {
        id: format!("space:{space}:{provider}"),
        agent: format!("space {name}"),
        tool: crate::domain::chat::SPACE_TOOL.into(),
        input: json!({
            "question": format!("0 {provider} subscription · pick 1"),
            "_options": options,
            "provider": provider,
            "space": space,
        }),
        ts: crate::engine::now_ms(),
    }
}

#[cfg(test)]
#[path = "thread_view_space_tests.rs"]
pub(crate) mod tests;
