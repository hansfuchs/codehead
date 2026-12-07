//! The tokens codehead minted (keychain service `codehead`, account `login/<harness>`), and the
//! harnesses' own keyring items it reads. 0 keychain calls in tests. macOS: `infra::keychain`
//! reads through `/usr/bin/security`: 0 password prompt after a new codehead build.

use crate::infra::keychain;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Keychain service of the minted tokens (`infra::trackers` keeps the Linear key there too).
const SERVICE: &str = "codehead";

/// A token older than this gets minted again at the next start (`claude setup-token`: 1 year).
const TOKEN_FRESH: Duration = Duration::from_hours(24 * 330);

/// How long a token of `claude setup-token` signs in.
const TOKEN_LIFE: Duration = Duration::from_hours(24 * 365);

/// A stored token and when it was minted (unix seconds; 0: unknown, pasted).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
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

/// The tokens this process read: 1 keychain read per harness and process (a spawn asks twice).
static READ: std::sync::Mutex<Vec<(String, Stored)>> = std::sync::Mutex::new(Vec::new());

fn remember(harness: &str, stored: Option<&Stored>) {
    let Ok(mut read) = READ.lock() else {
        return;
    };

    read.retain(|(name, _)| name != harness);

    if let Some(stored) = stored {
        read.push((harness.to_string(), stored.clone()));
    }
}

fn stored(harness: &str) -> Option<Stored> {
    if crate::infra::gh::test_offline() {
        return None;
    }

    // a token minted since by another process (`codehead account add`): its minted file differs
    let on_disk = minted_on_disk(harness);

    let known = READ.lock().ok().and_then(|read| {
        read.iter()
            .find(|(name, stored)| name == harness && on_disk.is_none_or(|minted| minted == stored.minted))
            .map(|(_, stored)| stored.clone())
    });

    if known.is_some() {
        return known;
    }

    let stored = keychain::read(SERVICE, &format!("login/{harness}")).and_then(|text| Stored::parse(&text))?;

    remember(harness, Some(&stored));

    Some(stored)
}

/// HARNESS's minted token.
pub(crate) fn token(harness: &str) -> Option<String> {
    stored(harness).map(|stored| stored.token)
}

/// When HARNESS's token was minted, outside the keychain: codehead's start asks `fresh` with
/// 0 keychain read.
fn minted_file(harness: &str) -> std::path::PathBuf {
    crate::engine::data_dir().join(format!("login-minted-{harness}"))
}

/// When HARNESS's token was minted, per its minted file. None: 0 file.
pub(crate) fn minted_on_disk(harness: &str) -> Option<u64> {
    std::fs::read_to_string(minted_file(harness))
        .ok()
        .and_then(|text| text.trim().parse::<u64>().ok())
}

/// HARNESS's token, per its minted file, is older than `TOKEN_LIFE`: it signs in 0 more.
pub(crate) fn expired(harness: &str) -> bool {
    minted_on_disk(harness).is_some_and(|minted| minted > 0 && now().saturating_sub(minted) >= TOKEN_LIFE.as_secs())
}

/// HARNESS's token, per its minted file, is older than `TOKEN_FRESH`: time to mint a new one.
pub(crate) fn due(harness: &str) -> bool {
    minted_on_disk(harness).is_some_and(|minted| minted > 0 && now().saturating_sub(minted) >= TOKEN_FRESH.as_secs())
}

/// HARNESS has a token minted less than `TOKEN_FRESH` ago. 0 minted file (a token of an older
/// codehead): the keychain says, once.
pub(super) fn fresh(harness: &str) -> bool {
    if let Some(minted) = minted_on_disk(harness) {
        return minted > 0 && now().saturating_sub(minted) < TOKEN_FRESH.as_secs();
    }

    let Some(stored) = stored(harness) else {
        return false;
    };

    let _ = std::fs::write(minted_file(harness), stored.minted.to_string());

    stored.fresh(now())
}

/// TOKEN of HARNESS into the keychain, minted now.
pub(crate) fn save(harness: &str, token: &str) -> Result<(), String> {
    let stored = Stored {
        token: token.trim().to_string(),
        minted: now(),
    };
    let value = serde_json::to_string(&stored).map_err(|error| error.to_string())?;

    keychain::write(SERVICE, &format!("login/{harness}"), &value)?;
    remember(harness, Some(&stored));

    let _ = std::fs::write(minted_file(harness), stored.minted.to_string());

    Ok(())
}

/// HARNESS's minted token gone.
pub(crate) fn remove(harness: &str) -> Result<(), String> {
    remember(harness, None);

    let _ = std::fs::remove_file(minted_file(harness));

    keychain::delete(SERVICE, &format!("login/{harness}"))
}

/// A harness's own keyring item (SERVICE, ACCOUNT), a JSON map of secrets: (variable, value)
/// pairs, the variable in upper case. Empty: 0 item, or not a map.
pub(super) fn foreign(service: &str, account: &str) -> Vec<(String, String)> {
    if crate::infra::gh::test_offline() {
        return Vec::new();
    }

    keychain::read(service, account).map_or_default(|text| secrets(&text))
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
