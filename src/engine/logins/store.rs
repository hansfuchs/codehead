//! The tokens codehead minted (keychain service `codehead`, account `login/<harness>`), and the
//! harnesses' own keyring items it reads. 0 keychain calls in tests.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Keychain service of the minted tokens (`infra::trackers` keeps the Linear key there too).
const SERVICE: &str = "codehead";

/// A token older than this gets minted again at the next start (`claude setup-token`: 1 year).
const TOKEN_FRESH: Duration = Duration::from_hours(24 * 330);

/// A stored token and when it was minted (unix seconds; 0: unknown, pasted).
#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Stored {
    pub token: String,
    #[serde(default)]
    pub minted: u64,
}

impl Stored {
    /// The keychain value TEXT: JSON, else a plain token.
    pub(super) fn parse(text: &str) -> Option<Self> {
        let stored = serde_json::from_str::<Self>(text).unwrap_or_else(|_| Self {
            token: text.trim().to_string(),
            minted: 0,
        });

        (!stored.token.is_empty()).then_some(stored)
    }

    /// Minted less than `TOKEN_FRESH` before NOW (unix seconds).
    pub(super) fn fresh(&self, now: u64) -> bool {
        self.minted > 0 && now.saturating_sub(self.minted) < TOKEN_FRESH.as_secs()
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

fn entry(harness: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, &format!("login/{harness}"))
        .map_err(|error| format!("keychain {SERVICE}/login/{harness}: {error}"))
}

fn stored(harness: &str) -> Option<Stored> {
    if crate::infra::gh::test_offline() {
        return None;
    }

    entry(harness)
        .ok()?
        .get_password()
        .ok()
        .and_then(|text| Stored::parse(&text))
}

/// HARNESS's minted token.
pub(super) fn token(harness: &str) -> Option<String> {
    stored(harness).map(|stored| stored.token)
}

/// HARNESS has a token minted less than `TOKEN_FRESH` ago.
pub(super) fn fresh(harness: &str) -> bool {
    stored(harness).is_some_and(|stored| stored.fresh(now()))
}

/// TOKEN of HARNESS into the keychain, minted now.
pub(super) fn save(harness: &str, token: &str) -> Result<(), String> {
    let value = serde_json::to_string(&Stored {
        token: token.trim().to_string(),
        minted: now(),
    })
    .map_err(|error| error.to_string())?;

    entry(harness)?
        .set_password(&value)
        .map_err(|error| format!("keychain {SERVICE}/login/{harness}: {error}"))
}

/// HARNESS's minted token gone.
pub(super) fn remove(harness: &str) -> Result<(), String> {
    entry(harness)?
        .delete_credential()
        .map_err(|error| format!("keychain {SERVICE}/login/{harness}: {error}"))
}

/// A harness's own keyring item (SERVICE, ACCOUNT), a JSON map of secrets: (variable, value)
/// pairs, the variable in upper case. Empty: 0 item, or not a map.
pub(super) fn foreign(service: &str, account: &str) -> Vec<(String, String)> {
    if crate::infra::gh::test_offline() {
        return Vec::new();
    }

    keyring::Entry::new(service, account)
        .and_then(|entry| entry.get_password())
        .map(|text| secrets(&text))
        .unwrap_or_default()
}

/// The string values of the JSON map TEXT, keyed by their upper-case names.
pub(super) fn secrets(text: &str) -> Vec<(String, String)> {
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str(text) else {
        return Vec::new();
    };

    map.into_iter()
        .filter_map(|(name, value)| value.as_str().map(|secret| (name.to_uppercase(), secret.to_string())))
        .collect()
}
