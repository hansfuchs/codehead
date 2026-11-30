//! Harness logins the sandbox hides. Claude Code on macOS keeps its login in the keychain, and
//! the sandbox hides `~/Library/Keychains`: 1 file there holds every item (the gh token too),
//! and Seatbelt allows a file whole or not at all. So the owner stores a token per harness once
//! (`codehead login-token <harness>`: keychain service `codehead`, account `login/<harness>`);
//! the host reads it outside the sandbox and sets the harness's login variable at each
//! sandboxed spawn. A harness with a login file in its state dir (`codex`, `opencode`) needs none.
//!
//! The variable: `[harness.<name>] login_env` in the config, else the built-in one.

use std::process::Command;

/// Keychain service of the stored tokens (`infra::trackers` keeps the Linear key there too).
const SERVICE: &str = "codehead";

/// Harnesses with their login in the macOS keychain: the variable each reads in its place.
const LOGIN_ENV: [(&str, &str); 2] = [("claude", "CLAUDE_CODE_OAUTH_TOKEN"), ("cursor", "CURSOR_API_KEY")];

/// HARNESS's login variable: the config's `login_env`, else the built-in one.
pub(crate) fn variable(harness: &str) -> Option<String> {
    crate::infra::config::harness_opt(harness, "login_env").or_else(|| built_in(harness).map(str::to_string))
}

fn built_in(harness: &str) -> Option<&'static str> {
    LOGIN_ENV
        .iter()
        .find(|(name, _)| *name == harness)
        .map(|(_, variable)| *variable)
}

fn account(harness: &str) -> String {
    format!("login/{harness}")
}

/// HARNESS's stored token (0 keychain calls in tests).
fn token(harness: &str) -> Option<String> {
    if crate::infra::gh::test_offline() {
        return None;
    }

    keyring::Entry::new(SERVICE, &account(harness))
        .and_then(|entry| entry.get_password())
        .ok()
        .map(|token| token.trim().to_string())
        .filter(|token| !token.is_empty())
}

/// VARIABLE is set in codehead's own env: the harness inherits it, the owner's value wins.
fn env_set(variable: &str) -> bool {
    std::env::var(variable).is_ok_and(|value| !value.trim().is_empty())
}

/// HARNESS's login variable on COMMAND, from its stored token. 0 change when codehead's own env
/// sets the variable or 0 token is stored.
pub(crate) fn apply(command: &mut Command, harness: &str) {
    let Some(variable) = variable(harness) else {
        return;
    };

    if env_set(&variable) {
        return;
    }

    if let Some(token) = token(harness) {
        command.env(variable, token);
    }
}

/// The hint for a sandboxed HARNESS whose login the sandbox hides: macOS, a keychain login,
/// 0 token, 0 variable in codehead's env. None in tests.
pub(crate) fn missing(harness: &str) -> Option<String> {
    if crate::infra::gh::test_offline() {
        return None;
    }

    let variable = variable(harness)?;

    hint(
        harness,
        cfg!(target_os = "macos"),
        env_set(&variable) || token(harness).is_some(),
    )
}

/// The hint for HARNESS on MACOS, when 0 login reaches its sandbox (FOUND: one does).
pub(super) fn hint(harness: &str, macos: bool, found: bool) -> Option<String> {
    let keychain = built_in(harness).is_some();

    (macos && keychain && !found).then(|| {
        format!(
            "{harness}: its login sits in the macOS keychain, which the sandbox hides. \
             Run `codehead login-token {harness}` once, then send a message."
        )
    })
}

/// `codehead login-token <harness> [--remove]`: the token from stdin (never an argument: shell
/// history, `ps`) into the keychain, or out of it.
pub(crate) fn main(args: &[String]) -> ! {
    let fail = crate::infra::terminal::fail;
    let harness = args.first().map_or("", String::as_str);

    if crate::engine::harnesses::get(harness).is_none() {
        fail("usage: codehead login-token <harness> [--remove]", 2);
    }

    let Some(variable) = variable(harness) else {
        fail(
            &format!("{harness}: 0 login variable. Set `login_env` under [harness.{harness}] in the config"),
            2,
        );
    };

    let entry = keyring::Entry::new(SERVICE, &account(harness))
        .unwrap_or_else(|error| fail(&format!("keychain {SERVICE}/{}: {error}", account(harness)), 1));

    if args.iter().any(|arg| arg == "--remove") {
        match entry.delete_credential() {
            Ok(()) => eprintln!("removed: keychain {SERVICE}/{}", account(harness)),
            Err(error) => fail(&format!("keychain {SERVICE}/{}: {error}", account(harness)), 1),
        }

        std::process::exit(0)
    }

    let token = read_token(harness, &variable);

    match entry.set_password(&token) {
        Ok(()) => eprintln!(
            "stored: keychain {SERVICE}/{}. Sandboxed {harness} sessions get it as ${variable} from their next start",
            account(harness)
        ),
        Err(error) => fail(&format!("keychain {SERVICE}/{}: {error}", account(harness)), 1),
    }

    std::process::exit(0)
}

/// 1 line from stdin: the token of HARNESS for VARIABLE.
fn read_token(harness: &str, variable: &str) -> String {
    use std::io::BufRead as _;

    let source = match harness {
        "claude" => " (`claude setup-token`)",
        "cursor" => " (cursor.com → dashboard → API keys)",
        _ => "",
    };

    eprintln!("{harness} token for ${variable}{source}, then enter:");

    let mut line = String::new();
    let _ = std::io::stdin().lock().read_line(&mut line);

    if line.trim().is_empty() {
        crate::infra::terminal::fail("0 token read", 2);
    }

    line.trim().to_string()
}

#[cfg(test)]
#[path = "logins_tests.rs"]
mod tests;
