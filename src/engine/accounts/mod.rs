//! Subscription accounts: an agent with `account = "work"` in its file runs its harness signed
//! in to that account, never to the harness's own login. An account is a (provider, name): the
//! provider is the login a harness runs, `claude` (Claude Code's: claude, hermes, openclaw) or
//! `codex`. Each account has a dir `<data>/accounts/<provider>/<name>`: the list of accounts is
//! the list of dirs, 0 keychain read.
//!
//! - claude: the token `claude setup-token` minted (keychain `codehead` / `login/claude@<name>`)
//!   in `CLAUDE_CODE_OAUTH_TOKEN`. Sessions, settings, MCP servers, skills stay in `~/.claude`.
//! - codex: the dir is the account's `CODEX_HOME`: its own login and sessions, the owner's
//!   config, rules, skills linked from `~/.codex`.

mod identity;
mod sign_in;
mod space_login;
mod space_state;

use std::path::{Path, PathBuf};
use std::process::Command;

pub(crate) use identity::{Identity, drop_account, identity};
pub(crate) use sign_in::main;
pub(crate) use space_login::{in_space, login_for, reach, reachable, works_in};
pub(crate) use space_state::{
    all_claude_projects, claude_dir, claude_projects, move_transcripts_of, prepare_claude_dir,
};

pub(crate) const PROVIDERS: [&str; 2] = ["claude", "codex"];

/// The variable Claude Code reads a login token from.
const CLAUDE_TOKEN: &str = "CLAUDE_CODE_OAUTH_TOKEN";

/// Variables that sign Claude Code in ahead of a token (an API key, a cloud provider): an
/// account agent runs without them.
const CLAUDE_OTHER_LOGINS: [&str; 5] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
];

/// Codex keeps an account's login in its dir, never in a keyring: the sandbox hides the
/// keyring, and the owner's `config.toml` may name one.
const CODEX_FILE_STORE: [&str; 2] = ["-c", "cli_auth_credentials_store=\"file\""];

/// What each codex account shares with `~/.codex`: config, instructions, hooks, rules, skills,
/// plugins. Its login, sessions, history and databases stay its own.
const CODEX_SHARED: [&str; 7] = [
    "config.toml",
    "AGENTS.md",
    "hooks.json",
    "rules",
    "skills",
    "plugins",
    "packages",
];

/// The provider of HARNESS's login. None: HARNESS has 0 accounts.
pub(crate) fn provider(harness: &str) -> Option<&'static str> {
    match harness {
        "claude" | "hermes" | "openclaw" => Some("claude"),
        "codex" => Some("codex"),
        _ => None,
    }
}

/// The accounts dir: 1 dir per provider in it, 1 per account in that.
pub(crate) fn root() -> PathBuf {
    crate::engine::data_dir().join("accounts")
}

/// The dir of account NAME of PROVIDER.
pub(crate) fn dir(provider: &str, name: &str) -> PathBuf {
    root().join(provider).join(name)
}

/// The key of HARNESS's usage on ACCOUNT: `claude@work`, or `claude` for its own login. Limits
/// and their fallbacks count per key: each account has its own.
pub(crate) fn key(harness: &str, account: Option<&str>) -> String {
    // a harness field with its model (`claude/opus`): the key leaves the model out
    let harness = harness.split('/').next().unwrap_or(harness);

    match account.filter(|name| !name.is_empty()) {
        Some(name) => format!("{harness}@{name}"),
        None => harness.to_string(),
    }
}

/// The harness of usage key KEY: `claude@work` → `claude`.
pub(crate) fn harness_of_key(key: &str) -> &str {
    key.split(['@', '/']).next().unwrap_or(key)
}

/// KEY for people: `Claude Code`, `Claude Code (work)`.
pub(crate) fn label(key: &str) -> String {
    let harness = harness_of_key(key);
    let name = crate::engine::harnesses::get(harness).map_or(harness, |known| known.label);

    match key.split('/').next().and_then(|key| key.split_once('@')) {
        Some((_, account)) => format!("{name} ({account})"),
        None => name.to_string(),
    }
}

/// The accounts of PROVIDER, by name.
pub(crate) fn names(provider: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(root().join(provider)) else {
        return Vec::new();
    };

    let mut names: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| crate::engine::roster::valid_name(name))
        .collect();

    names.sort();
    names
}

/// Account NAME of PROVIDER has its login: claude its dir (made once the token is stored),
/// codex its `auth.json`.
pub(crate) fn signed_in(provider: &str, name: &str) -> bool {
    match provider {
        "codex" => dir(provider, name).join("auth.json").is_file(),
        _ => dir(provider, name).is_dir(),
    }
}

/// The step that signs account NAME of PROVIDER in.
pub(crate) fn sign_in_hint(provider: &str, name: &str) -> String {
    format!("run `codehead account add {provider} {name}` in a terminal (a browser sign-in)")
}

/// The provider of account NAME of HARNESS. Err: HARNESS has 0 accounts, or NAME is one no
/// account can have (a dir name, a keychain account).
pub(crate) fn validate(harness: &str, name: &str) -> Result<&'static str, String> {
    let Some(provider) = provider(harness) else {
        return Err(format!(
            "{harness}@{name}: {harness} has 0 accounts (claude, hermes, openclaw, codex have)"
        ));
    };

    if !crate::engine::roster::valid_name(name) {
        return Err(format!(
            "account {name:?}: a letter, then letters, digits, - or _ (max. 32)"
        ));
    }

    Ok(provider)
}

/// Why HARNESS can not run on ACCOUNT: `validate`, or 0 login for the account (claude: its
/// token read; expired after 1 year).
pub(crate) fn check(harness: &str, account: Option<&str>) -> Result<(), String> {
    let Some(name) = account.filter(|name| !name.is_empty()) else {
        return Ok(());
    };

    let provider = validate(harness, name)?;
    let key = key(provider, Some(name));
    let expired = provider == "claude" && crate::engine::logins::store::expired(&key);
    let found = signed_in(provider, name) && (provider != "claude" || claude_token(name).is_some());

    match (found, expired) {
        (true, false) => Ok(()),
        (true, true) => Err(format!(
            "claude account {name}: its token is 1 year old, 0 longer valid: {}, then send a message",
            sign_in_hint(provider, name)
        )),
        (false, _) => Err(format!(
            "{provider} account {name} has 0 login: {}, then send a message",
            sign_in_hint(provider, name)
        )),
    }
}

/// The login of HARNESS on COMMAND: ACCOUNT's, else, in a sandbox (CONFINED: the keychain
/// hidden), the harness's stored token. Err (`check`): the harness's own login never stands in
/// for an account's.
pub(crate) fn apply(command: &mut Command, harness: &str, account: Option<&str>, confined: bool) -> Result<(), String> {
    check(harness, account)?;

    let (Some(name), Some(provider)) = (account.filter(|name| !name.is_empty()), provider(harness)) else {
        if confined {
            crate::engine::logins::apply(command, harness);
        }

        return Ok(());
    };

    if provider == "codex" {
        let home = dir(provider, name);
        let spaces = crate::domain::spaces::all();
        let account = key(provider, Some(name));
        let held = spaces.iter().find(|space| space.subscriptions.contains(&account));

        // an account of a space: its own config.toml, 0 MCP server of another space in it
        if let Some(space) = held {
            link_shared(&home, &codex_home(), &CODEX_SHARED[1..]);
            space_state::write_codex_config(&home, &codex_home(), &spaces, &space.id);
        } else {
            link_shared(&home, &codex_home(), &CODEX_SHARED);
        }

        command.env("CODEX_HOME", home);
        return Ok(());
    }

    let token = claude_token(name).ok_or_else(|| format!("claude account {name}: 0 token"))?;

    sign_claude_in(command, harness, &token);

    Ok(())
}

/// When HARNESS's ACCOUNT was last signed in: a new sign-in restarts an idle session. Only a
/// claude account counts: its token goes in at the start, codex reads its `auth.json` live.
pub(crate) fn stamp(harness: &str, account: Option<&str>) -> u64 {
    match (provider(harness), account.filter(|name| !name.is_empty())) {
        (Some("claude"), Some(name)) => {
            crate::engine::logins::store::minted_on_disk(&key("claude", Some(name))).unwrap_or(0)
        }
        _ => 0,
    }
}

/// HARNESS's ACCOUNT, a claude one, has a token that turns 1 year old within 35 days: the
/// step that renews it. 0 renewal: the token stops, the agent with it.
pub(crate) fn renewal(harness: &str, account: Option<&str>) -> Option<String> {
    let name = account.filter(|name| !name.is_empty())?;
    let due = provider(harness) == Some("claude") && crate::engine::logins::store::due(&key("claude", Some(name)));

    due.then(|| {
        format!(
            "claude account {name}: its token stops within 35 days: {}",
            sign_in_hint("claude", name)
        )
    })
}

/// The arguments a codex command of ACCOUNT runs with: its login in its dir.
pub(crate) fn codex_args(account: Option<&str>) -> &'static [&'static str] {
    match account.filter(|name| !name.is_empty()) {
        Some(_) => &CODEX_FILE_STORE,
        None => &[],
    }
}

/// HARNESS (Claude Code's login) on COMMAND signed in with TOKEN: 0 other login of the owner's
/// env ahead of it. A `login_env` in the config: TOKEN there too.
fn sign_claude_in(command: &mut Command, harness: &str, token: &str) {
    for variable in CLAUDE_OTHER_LOGINS {
        command.env_remove(variable);
    }

    command.env(CLAUDE_TOKEN, token);

    if let Some(variable) = crate::engine::logins::get(harness).map(crate::engine::logins::variable) {
        command.env(variable, token);
    }
}

/// The token of claude account NAME: 1 keychain read per process.
fn claude_token(name: &str) -> Option<String> {
    crate::engine::logins::store::token(&key("claude", Some(name)))
}

/// The owner's own codex home: `$CODEX_HOME`, else `~/.codex`.
fn codex_home() -> PathBuf {
    std::env::var_os("CODEX_HOME")
        .filter(|home| !home.is_empty())
        .map_or_else(|| crate::infra::config::home().join(".codex"), PathBuf::from)
}

/// The shared entries NAMES of OWN in the account home HOME: each a link to OWN's, at each start.
/// An agent writes its account home (its login, sessions): a config, hook or rule it put in a
/// link's place would run at the account's next start, maybe outside the sandbox. So anything
/// else there moves aside (`<name>.replaced`), and an entry OWN has 0 of goes the same way.
fn link_shared(home: &Path, own: &Path, names: &[&str]) {
    for name in names {
        let source = own.join(name);
        let target = home.join(name);
        let link = std::fs::read_link(&target).ok();
        if link.as_ref() == Some(&source) && source.exists() {
            continue;
        }

        // a file or dir in the link's place: aside (a link: `swap_link` replaces it)
        if link.is_none() && std::fs::symlink_metadata(&target).is_ok() {
            move_aside(&target);
        }

        if source.exists() {
            swap_link(&source, &target);
        } else if link.is_some() {
            let _ = std::fs::remove_file(&target);
        }
    }
}

/// TARGET a link to SOURCE in 1 rename: an agent that starts at the same time on the account
/// never finds TARGET missing.
fn swap_link(source: &Path, target: &Path) {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    let number = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut temp = target.as_os_str().to_owned();

    temp.push(format!(".link-{}-{number}", std::process::id()));
    let temp = PathBuf::from(temp);

    let _ = std::fs::remove_file(&temp);

    if std::os::unix::fs::symlink(source, &temp).is_ok() && std::fs::rename(&temp, target).is_err() {
        let _ = std::fs::remove_file(&temp);
    }
}

/// PATH (a file or dir) renamed to `<name>.replaced` (an older one there: gone).
fn move_aside(path: &Path) {
    let mut aside = path.as_os_str().to_owned();

    aside.push(".replaced");
    let aside = PathBuf::from(aside);

    let _ = std::fs::remove_dir_all(&aside).or_else(|_| std::fs::remove_file(&aside));
    let _ = std::fs::rename(path, &aside);
}

#[cfg(test)]
#[path = "accounts_tests.rs"]
mod tests;
