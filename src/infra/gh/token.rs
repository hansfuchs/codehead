//! The token of 1 gh login (`gh auth token --user`): a thread of a space calls GitHub as its
//! space's user. Host memory only: never in a file, a log or a sandbox's env.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// The token of gh login USER, read once per process. None: 0 user, 0 such login (asked again
/// next time: the owner may log in meanwhile).
pub(crate) fn token(user: &str) -> Option<String> {
    static TOKENS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

    if user.is_empty() {
        return None;
    }

    let mut tokens = TOKENS.get_or_init(Mutex::default).lock().ok()?;
    if let Some(token) = tokens.get(user) {
        return Some(token.clone());
    }

    let token = read(user)?;

    tokens.insert(user.to_string(), token.clone());

    Some(token)
}

fn read(user: &str) -> Option<String> {
    let gh = crate::infra::pushlock::real_bin("gh")?;
    let output = std::process::Command::new(gh)
        .args(["auth", "token", "--user", user])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let token = String::from_utf8(output.stdout).ok()?.trim().to_string();

    (output.status.success() && !token.is_empty()).then_some(token)
}
