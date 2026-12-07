//! The interactive steps of the logins (`Source`): at codehead's start for each harness that is
//! due, or `codehead login-token <harness>`.

use std::time::Duration;

use super::{Login, Source, env_set, get, mint, store, variable};

/// A failed or skipped step waits this long before the next start tries again.
const SKIP_FOR: Duration = Duration::from_hours(24);

fn marker(harness: &str, kind: &str) -> std::path::PathBuf {
    crate::engine::data_dir().join(format!("login-{kind}-{harness}"))
}

fn skipped_lately(harness: &str) -> bool {
    std::fs::metadata(marker(harness, "skip"))
        .and_then(|meta| meta.modified())
        .is_ok_and(|at| at.elapsed().is_ok_and(|age| age < SKIP_FOR))
}

/// LOGIN's login exists where its sandbox finds it: `FileStore` its file (or a sign-in codehead
/// ran); every other source: yes (its values say).
pub(super) fn signed_in(login: &Login) -> bool {
    match &login.source {
        Source::FileStore { file, .. } => {
            crate::infra::config::home().join(file).exists() || marker(login.harness, "done").exists()
        }
        _ => true,
    }
}

/// LOGIN needs its interactive step at codehead's start: its OS hides the login, the harness is
/// installed and sandboxed, 0 variable in the env, 0 recent skip, and its source lacks a login.
fn due(login: &Login) -> bool {
    let installed =
        crate::engine::harnesses::get(login.harness).is_some_and(|harness| crate::infra::paths::on_path(harness.bin));
    let sandboxed = crate::infra::config::sandbox().tier != "off" && crate::infra::sandbox::backend().is_ok();

    let asked = login.hidden_on.contains(&std::env::consts::OS)
        && installed
        && sandboxed
        && !env_set(&variable(login))
        && !skipped_lately(login.harness);

    // last: `fresh` reads the keychain where a token of an older codehead has 0 minted file
    if !asked {
        return false;
    }

    match &login.source {
        Source::Mint { .. } => !store::fresh(login.harness),
        Source::FileStore { .. } => !signed_in(login),
        Source::Borrow(_) | Source::Keyring { .. } => false,
    }
}

/// At codehead's start, on a terminal: the step of each harness that is due (`due`). A failed
/// step says why and waits `SKIP_FOR`; codehead starts either way.
pub(crate) fn ensure_at_start() {
    use std::io::IsTerminal as _;

    if crate::infra::gh::test_offline() || !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return;
    }

    for login in super::LOGINS.iter().filter(|login| due(login)) {
        eprintln!(
            "codehead: the sandbox hides {}'s login. Sign in in the browser (ctrl+c skips).",
            login.harness
        );

        match sign_in(login, false) {
            Ok(done) => eprintln!("codehead: {done}"),
            Err(error) => {
                let _ = std::fs::write(marker(login.harness, "skip"), &error);

                eprintln!(
                    "codehead: {}: {error}. Next try in 24 h, or `codehead login-token {}`.",
                    login.harness, login.harness
                );
                wait_for_enter();
            }
        }
    }
}

/// The 1st screen takes the terminal over: the owner reads the failure first.
fn wait_for_enter() {
    use std::io::BufRead as _;

    eprintln!("enter: continue");

    let _ = std::io::stdin().lock().read_line(&mut String::new());
}

/// Why HARNESS's last start step failed, within `SKIP_FOR`.
pub(super) fn last_error(harness: &str) -> Option<String> {
    if !skipped_lately(harness) {
        return None;
    }

    std::fs::read_to_string(marker(harness, "skip"))
        .ok()
        .filter(|text| !text.trim().is_empty())
}

/// LOGIN's interactive step; ASKED: the owner ran `codehead login-token` (a piped token counts).
/// Ok: what was done.
pub(super) fn sign_in(login: &Login, asked: bool) -> Result<String, String> {
    use std::io::IsTerminal as _;

    let harness = login.harness;

    match &login.source {
        Source::Mint { .. } if asked && !std::io::stdin().is_terminal() => {
            store::save(harness, &read_token()?)?;
            Ok(format!("stored: keychain codehead/login/{harness}"))
        }
        Source::Mint { command, marks } => {
            store::save(harness, &mint::run(command, *marks)?)?;
            Ok(format!(
                "{harness} token stored (keychain codehead/login/{harness}). Sandboxed sessions get it from their next start"
            ))
        }
        Source::Borrow(owner) => {
            let owner = get(owner).ok_or_else(|| format!("{harness}: 0 login entry of {owner}"))?;

            sign_in(owner, asked)
        }
        Source::Keyring { service, .. } => Err(format!(
            "{harness} keeps its login in its own keyring ({service}): sign in with {harness}; codehead reads it at each spawn"
        )),
        Source::FileStore { value, command, .. } => sign_in_to_file(login, value, command),
    }
}

/// COMMAND on the terminal with LOGIN's variable at VALUE: the harness signs in into its file.
fn sign_in_to_file(login: &Login, value: &str, command: &[&str]) -> Result<String, String> {
    let (program, args) = command.split_first().ok_or("0 sign-in command")?;
    let status = std::process::Command::new(program)
        .args(args)
        .env(variable(login), value)
        .status()
        .map_err(|error| format!("{program}: {error}"))?;

    if !status.success() {
        return Err(format!("`{}` ended with {status}", command.join(" ")));
    }

    let _ = std::fs::write(marker(login.harness, "done"), b"");

    Ok(format!("{} signed in for the sandbox", login.harness))
}

/// 1 line from piped stdin: a token.
pub(crate) fn read_token() -> Result<String, String> {
    use std::io::BufRead as _;

    let mut line = String::new();
    let _ = std::io::stdin().lock().read_line(&mut line);
    let token = line.trim().to_string();

    if token.is_empty() {
        return Err("0 token read".into());
    }

    Ok(token)
}
