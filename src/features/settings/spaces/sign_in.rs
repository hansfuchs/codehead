//! `+ Claude Code` / `+ Codex`: a browser sign-in (`codehead account add`, the TUI suspends for
//! it) into a new account named for the space, its key into the space's subscriptions.

use super::editor::Editor;
use crate::domain::spaces::Space;
use crate::engine::accounts;

/// A sign-in the screen runs: the account NAME of PROVIDER. NEW: a new subscription (else a
/// renewal of 1 the space has).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SignIn {
    pub(crate) provider: String,
    pub(crate) name: String,
    pub(super) new: bool,
}

/// The account name of a new subscription of PROVIDER in space ID: ID, else `ID-2`, `ID-3`, …
/// past the names taken (an account there is, a key of SPACES).
pub(super) fn account_name(provider: &str, id: &str, spaces: &[&Space]) -> String {
    let base = if crate::engine::roster::valid_name(id) {
        id.to_string()
    } else {
        format!("space-{id}")
    };

    let known = accounts::names(provider);

    let taken = |name: &str| {
        let key = accounts::key(provider, Some(name));

        known.iter().any(|account| account == name) || spaces.iter().any(|space| space.subscriptions.contains(&key))
    };

    std::iter::once(base.clone())
        .chain((2..usize::MAX).map(|count| format!("{base}-{count}")))
        .find(|name| !taken(name))
        .unwrap_or(base)
}

/// The sign-in of subscription KEY again (`r`). None: a default login (its harness signs it in).
pub(super) fn renewal(key: &str) -> Option<SignIn> {
    let (harness, name) = key.split_once('@')?;

    Some(SignIn {
        provider: accounts::provider(harness)?.to_string(),
        name: name.to_string(),
        new: false,
    })
}

impl Editor {
    /// The sign-in ended (CAUSE: why the command failed). A login another space of OTHERS holds
    /// already: the new account dropped. true: a new key went into the space.
    pub(super) fn signed_in(&mut self, sign_in: &SignIn, cause: Option<String>, others: &[Space]) -> bool {
        let SignIn { provider, name, new } = sign_in;
        let key = accounts::key(provider, Some(name));

        if !accounts::signed_in(provider, name) {
            let cause = cause.unwrap_or_else(|| "0 login".into());

            self.error(format!(
                "✕ {key} · {cause} · {}",
                accounts::sign_in_hint(provider, name)
            ));
            return false;
        }

        let identity = accounts::identity(&key, &self.space.id).unwrap_or_default();

        if *new && let Some(holder) = holder(&identity, others) {
            accounts::drop_account(provider, name);
            self.error(format!("✕ {} is in {holder} already · sign-in dropped", identity.email));
            return false;
        }

        let about: Vec<&str> = [key.as_str(), &identity.email, &identity.plan]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect();

        self.done(format!("✓ {}", about.join(" · ")));

        if !*new || self.space.subscriptions.contains(&key) {
            self.refresh();
            return false;
        }

        self.space.subscriptions.push(key);
        self.refresh();

        true
    }
}

/// The name of the space of OTHERS with a subscription signed in as IDENTITY.
fn holder(identity: &accounts::Identity, others: &[Space]) -> Option<String> {
    if identity.id.is_empty() {
        return None;
    }

    others
        .iter()
        .find(|space| {
            space
                .subscriptions
                .iter()
                .any(|key| accounts::identity(key, &space.id).is_some_and(|other| other.id == identity.id))
        })
        .map(|space| space.name.clone())
}
