//! `codehead account`: list the accounts, sign 1 in (a browser sign-in on the terminal; the
//! agent form runs it too), remove 1.

use std::io::IsTerminal as _;

use super::{CODEX_FILE_STORE, CODEX_SHARED, PROVIDERS, codex_home, dir, key, link_shared, names, signed_in};
use crate::engine::logins::{mint, read_token, store};

const USAGE: &str =
    "usage: codehead account [list | add <claude|codex> <name> | remove <claude|codex> <name> [--force]]";

/// `codehead account …`: see `USAGE`.
pub(crate) fn main(args: &[String]) -> ! {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();

    let outcome = match words.as_slice() {
        [] | ["list"] => Ok(list()),
        ["add", provider, name] => add(provider, name),
        ["remove", provider, name] => remove(provider, name, false),
        ["remove", provider, name, "--force"] | ["remove", "--force", provider, name] => remove(provider, name, true),
        _ => Err(USAGE.to_string()),
    };

    match outcome {
        Ok(done) => println!("{done}"),
        Err(error) => crate::infra::terminal::fail(&error, 1),
    }

    std::process::exit(0)
}

/// Each account: its provider, name, login, and the agents on it.
fn list() -> String {
    let agents = crate::engine::roster::active();

    let lines: Vec<String> = PROVIDERS
        .iter()
        .flat_map(|provider| names(provider).into_iter().map(move |name| (*provider, name)))
        .map(|(provider, name)| {
            let users = users(&agents, provider, &name);

            let login = match (signed_in(provider, &name), super::renewal(provider, Some(&name))) {
                (true, None) => "signed in",
                (true, Some(_)) => "signed in, token stops within 35 days: add it again",
                (false, _) => "0 login",
            };

            format!("{provider}@{name}  {login}  agents: {}", users.join(", "))
        })
        .collect();
    if lines.is_empty() {
        return format!("0 accounts. {USAGE}");
    }

    lines.join("\n")
}

/// The provider and name of an account, checked.
fn valid(provider: &str, name: &str) -> Result<(), String> {
    if !PROVIDERS.contains(&provider) {
        return Err(format!("provider {provider:?}: claude or codex. {USAGE}"));
    }

    super::validate(provider, name).map(|_| ())
}

/// Sign account NAME of PROVIDER in. Ok: what was done.
fn add(provider: &str, name: &str) -> Result<String, String> {
    valid(provider, name)?;

    if provider == "codex" {
        return add_codex(name);
    }

    // piped stdin: a token minted elsewhere (never an argument: shell history, `ps`)
    let token = if std::io::stdin().is_terminal() {
        println!(
            "Sign in with the claude.ai account of `{name}` in the browser. Another account signed in there: open the link in a private window."
        );
        mint::run(&["claude", "setup-token"], ("sk-ant-oat", "Store"))?
    } else {
        read_token()?
    };

    store::save(&key(provider, Some(name)), &token)?;
    std::fs::create_dir_all(dir(provider, name)).map_err(|error| error.to_string())?;

    Ok(format!(
        "claude account {name} signed in. Agents on `claude@{name}` use it from their next message."
    ))
}

fn add_codex(name: &str) -> Result<String, String> {
    let home = dir("codex", name);

    std::fs::create_dir_all(&home).map_err(|error| format!("{}: {error}", home.display()))?;
    link_shared(&home, &codex_home(), &CODEX_SHARED);

    println!("Sign in with the ChatGPT account of `{name}` in the browser.");

    let status = std::process::Command::new("codex")
        .args(CODEX_FILE_STORE)
        .arg("login")
        .env("CODEX_HOME", &home)
        .status()
        .map_err(|error| format!("codex: {error}"))?;
    if !status.success() || !signed_in("codex", name) {
        return Err(format!("`codex login` ended with {status}, 0 login stored"));
    }

    Ok(format!(
        "codex account {name} signed in. Agents on `codex@{name}` use it from their next message."
    ))
}

/// The names of AGENTS on account NAME of PROVIDER.
fn users<'a>(agents: &'a [crate::engine::roster::Agent], provider: &str, name: &str) -> Vec<&'a str> {
    agents
        .iter()
        .filter(|agent| agent.account.as_deref() == Some(name) && super::provider(&agent.harness) == Some(provider))
        .map(|agent| agent.name.as_str())
        .collect()
}

/// Account NAME of PROVIDER gone: its login, its dir (a codex account's sessions too). Agents
/// on it: 0 remove (their next message would fail to sign in) without FORCE.
fn remove(provider: &str, name: &str, force: bool) -> Result<String, String> {
    valid(provider, name)?;

    let agents = crate::engine::roster::active();
    let users = users(&agents, provider, name);
    if !users.is_empty() && !force {
        return Err(format!(
            "{provider} account {name}: agents {} use it. Move them to another account (agent form), or add --force",
            users.join(", ")
        ));
    }

    let token_gone = provider == "claude" && store::remove(&key(provider, Some(name))).is_ok();
    let path = dir(provider, name);
    if !path.exists() && !token_gone {
        return Err(format!("{provider} account {name}: 0 such account"));
    }

    if path.exists() {
        std::fs::remove_dir_all(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    }

    // the token stays valid at the provider: 0 revoke API for it
    let revoke = if provider == "claude" {
        ". The token stays valid until it runs out: revoke it in the claude.ai account settings"
    } else {
        ""
    };

    Ok(format!("{provider} account {name} removed{revoke}"))
}
