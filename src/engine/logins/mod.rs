//! Harness logins the sandbox hides. The macOS sandbox hides `~/Library/Keychains` (1 file holds
//! every item, the gh token too: Seatbelt allows a file whole or not at all), the Linux one the
//! D-Bus bus (Secret Service). A harness with its login there says "not logged in" inside. So
//! the host, outside the sandbox, gets the login to it in 1 of 4 ways (`Source`), at each
//! sandboxed spawn. A harness with a login file in its state dir (`codex`, `opencode`, `pi`,
//! `devin`, …) needs none.
//!
//! Interactive steps (a browser sign-in) run at codehead's start, before the 1st screen
//! (`start`), or with `codehead login-token <harness>`.

mod mint;
mod start;
mod store;

use std::process::Command;

pub(crate) use start::ensure_at_start;

/// How the login of a harness reaches its sandbox.
pub(crate) enum Source {
    /// COMMAND mints a long-lived token (a browser sign-in) and prints it: MARKS.0 its prefix,
    /// MARKS.1 the text after it. codehead keeps it (keychain `codehead/login/<harness>`), the
    /// variable carries it.
    Mint {
        command: &'static [&'static str],
        marks: (&'static str, &'static str),
    },
    /// The token another harness minted (a harness that runs Claude Code's login).
    Borrow(&'static str),
    /// The harness's own keyring item (SERVICE, ACCOUNT): a JSON map of its secrets, each one
    /// passed as its variable (upper case).
    Keyring {
        service: &'static str,
        account: &'static str,
    },
    /// With the variable set to VALUE the harness keeps its login in FILE (under $HOME, in its
    /// state dir: writable in the sandbox, refreshes stay). COMMAND signs in once outside.
    FileStore {
        value: &'static str,
        command: &'static [&'static str],
        file: &'static str,
    },
}

/// A harness whose login the sandbox hides, and how it gets there.
pub(crate) struct Login {
    pub harness: &'static str,
    /// The variable the harness reads in place of its hidden login (`Keyring`: unused).
    pub variable: &'static str,
    /// The OSes (`std::env::consts::OS`) whose sandbox hides the login.
    pub hidden_on: &'static [&'static str],
    pub source: Source,
}

pub(crate) const LOGINS: [Login; 5] = [
    Login {
        harness: "claude",
        variable: "CLAUDE_CODE_OAUTH_TOKEN",
        hidden_on: &["macos"],
        source: Source::Mint {
            command: &["claude", "setup-token"],
            marks: ("sk-ant-oat", "Store"),
        },
    },
    Login {
        harness: "hermes",
        variable: "CLAUDE_CODE_OAUTH_TOKEN",
        hidden_on: &["macos"],
        source: Source::Borrow("claude"),
    },
    Login {
        harness: "openclaw",
        variable: "CLAUDE_CODE_OAUTH_TOKEN",
        hidden_on: &["macos"],
        source: Source::Borrow("claude"),
    },
    Login {
        harness: "cursor",
        variable: "AGENT_CLI_CREDENTIAL_STORE",
        hidden_on: &["macos"],
        source: Source::FileStore {
            value: "file",
            command: &["cursor-agent", "login"],
            file: ".cursor/auth.json",
        },
    },
    Login {
        harness: "goose",
        variable: "",
        hidden_on: &["macos", "linux"],
        source: Source::Keyring {
            service: "goose",
            account: "secrets",
        },
    },
];

/// The login entry of HARNESS.
pub(crate) fn get(harness: &str) -> Option<&'static Login> {
    LOGINS.iter().find(|login| login.harness == harness)
}

/// LOGIN's variable: the config's `[harness.<name>] login_env`, else the built-in one.
fn variable(login: &Login) -> String {
    crate::infra::config::harness_opt(login.harness, "login_env").unwrap_or_else(|| login.variable.to_string())
}

/// VARIABLE is set in codehead's own env: the harness inherits it, the owner's value wins.
fn env_set(variable: &str) -> bool {
    !variable.is_empty() && std::env::var(variable).is_ok_and(|value| !value.trim().is_empty())
}

/// What LOGIN's sandbox gets: (variable, value) pairs. Empty: 0 login found.
fn values(login: &Login) -> Vec<(String, String)> {
    let variable = variable(login);

    match &login.source {
        Source::Mint { .. } => store::token(login.harness)
            .map(|token| vec![(variable, token)])
            .unwrap_or_default(),
        Source::Borrow(owner) => store::token(owner)
            .map(|token| vec![(variable, token)])
            .unwrap_or_default(),
        Source::Keyring { service, account } => store::foreign(service, account),
        Source::FileStore { value, .. } => vec![(variable, (*value).to_string())],
    }
}

/// HARNESS's login on COMMAND, in its sandbox on an OS that hides it. 0 change for a variable
/// codehead's own env sets.
pub(crate) fn apply(command: &mut Command, harness: &str) {
    let Some(login) = get(harness).filter(|login| login.hidden_on.contains(&std::env::consts::OS)) else {
        return;
    };

    for (variable, value) in values(login) {
        if !env_set(&variable) {
            command.env(variable, value);
        }
    }
}

/// The hint for a sandboxed HARNESS whose login 0 way reaches. None in tests.
pub(crate) fn missing(harness: &str) -> Option<String> {
    if crate::infra::gh::test_offline() {
        return None;
    }

    let login = get(harness)?;
    let found = env_set(&variable(login)) || !values(login).is_empty() && start::signed_in(login);
    let hint = hint(login, std::env::consts::OS, found)?;

    let owner = match login.source {
        Source::Borrow(owner) => owner,
        _ => harness,
    };

    Some(match start::last_error(owner) {
        Some(error) => format!("{hint} Last try at codehead's start: {error}"),
        None => hint,
    })
}

/// The hint for LOGIN on OS, when 0 login reaches its sandbox (FOUND: one does).
pub(super) fn hint(login: &Login, os: &str, found: bool) -> Option<String> {
    if !login.hidden_on.contains(&os) || found {
        return None;
    }

    let harness = login.harness;

    let step = match &login.source {
        Source::Mint { .. } | Source::FileStore { .. } => {
            format!("Run `codehead login-token {harness}` in a terminal")
        }
        Source::Borrow(owner) => format!("Run `codehead login-token {owner}` in a terminal"),
        Source::Keyring { .. } => format!("Sign in to {harness} outside codehead (codehead reads its keyring)"),
    };

    Some(format!(
        "{harness}: its login sits where the sandbox hides it ({os}). {step}, then send a message."
    ))
}

/// `codehead login-token <harness> [--remove]`: the interactive step of its source; piped stdin:
/// a token from it (never an argument: shell history, `ps`). `--remove`: the stored token gone.
pub(crate) fn main(args: &[String]) -> ! {
    let fail = crate::infra::terminal::fail;
    let harness = args.first().map_or("", String::as_str);

    let Some(login) = get(harness) else {
        let names: Vec<&str> = LOGINS.iter().map(|login| login.harness).collect();

        fail(
            &format!(
                "usage: codehead login-token <harness> [--remove]; harness: {}",
                names.join(", ")
            ),
            2,
        );
    };

    let outcome = if args.iter().any(|arg| arg == "--remove") {
        store::remove(harness).map(|()| format!("removed: keychain codehead/login/{harness}"))
    } else {
        start::sign_in(login, true)
    };

    match outcome {
        Ok(done) => eprintln!("{done}"),
        Err(error) => fail(&error, 1),
    }

    std::process::exit(0)
}

#[cfg(test)]
#[path = "logins_tests.rs"]
mod tests;
