//! Who a subscription is signed in as: its login e-mail, plan, account id. Read from the files
//! the harness keeps (`.claude.json`, codex's `auth.json`), 0 network, 0 keychain.

use std::path::{Path, PathBuf};

use serde_json::Value;

/// The login behind a subscription key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Identity {
    pub(crate) email: String,
    /// `Team`, `Max`, `Plus`; empty: unknown.
    pub(crate) plan: String,
    /// The provider's id of the login: 2 keys with 1 id are 1 login.
    pub(crate) id: String,
}

/// The login of KEY (`claude@work`, `codex`) in space SPACE. None: 0 file says.
/// shortcut: a claude account signs in with a `setup-token`, which writes 0 identity: its
/// `.claude.json` holds 1 once a thread of SPACE ran on it. Ask the API when that is too late.
pub(crate) fn identity(key: &str, space: &str) -> Option<Identity> {
    let account = key.split_once('@').map(|(_, name)| name);

    match (super::provider(super::harness_of_key(key))?, account) {
        ("claude", None) => claude(&claude_home().join(".claude.json")),
        ("claude", Some(_)) => claude(
            &crate::engine::data_dir()
                .join("spaces")
                .join(space)
                .join("claude")
                .join(".claude.json"),
        ),
        (_, None) => codex(&super::codex_home().join("auth.json")),
        (provider, Some(name)) => codex(&super::dir(provider, name).join("auth.json")),
    }
}

/// The file of Claude Code's own login: `$CLAUDE_CONFIG_DIR`, else the home dir.
fn claude_home() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|dir| !dir.is_empty())
        .map_or_else(crate::infra::config::home, PathBuf::from)
}

fn claude(path: &Path) -> Option<Identity> {
    let value: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let account = value.get("oauthAccount")?;

    let text = |name: &str| {
        account
            .get(name)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };

    let kind = text("organizationType");

    Some(Identity {
        email: text("emailAddress"),
        plan: title(kind.strip_prefix("claude_").unwrap_or(&kind)),
        id: text("accountUuid"),
    })
}

/// Codex's `auth.json`: the claims of its `id_token`.
fn codex(path: &Path) -> Option<Identity> {
    let value: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let token = value.pointer("/tokens/id_token")?.as_str()?;
    let claims = token.split('.').nth(1).and_then(decode)?;
    let claims: Value = serde_json::from_slice(&claims).ok()?;
    let auth = claims.get("https://api.openai.com/auth");

    let text = |from: Option<&Value>, name: &str| {
        from.and_then(|found| found.get(name))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };

    let email = text(Some(&claims), "email");
    let user = text(auth, "chatgpt_user_id");

    Some(Identity {
        plan: title(&text(auth, "chatgpt_plan_type")),
        id: if user.is_empty() { email.clone() } else { user },
        email,
    })
}

/// `team` → `Team`.
fn title(word: &str) -> String {
    let mut letters = word.chars();

    letters
        .next()
        .map_or_default(|first| first.to_uppercase().chain(letters).collect())
}

/// base64url (padding optional) → bytes. None: a letter outside the alphabet.
pub(super) fn decode(text: &str) -> Option<Vec<u8>> {
    let mut bits = 0u32;
    let mut held = 0;
    let mut bytes = Vec::new();

    for letter in text.trim_end_matches('=').bytes() {
        let sextet = match letter {
            b'A'..=b'Z' => letter - b'A',
            b'a'..=b'z' => letter - b'a' + 26,
            b'0'..=b'9' => letter - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        };

        bits = ((bits << 6) | u32::from(sextet)) & 0xff_ffff;
        held += 6;

        if held >= 8 {
            held -= 8;
            bytes.push((bits >> held) as u8);
        }
    }

    Some(bytes)
}

/// Account NAME of PROVIDER gone, its login with it: a sign-in a space form dropped. Tests: 0
/// keychain.
pub(crate) fn drop_account(provider: &str, name: &str) {
    if provider == "claude" && !crate::infra::gh::test_offline() {
        let _ = crate::engine::logins::store::remove(&super::key(provider, Some(name)));
    }

    let _ = std::fs::remove_dir_all(super::dir(provider, name));
}

#[cfg(test)]
#[path = "accounts_identity_tests.rs"]
mod tests;
