//! The OS keychain. macOS: through `/usr/bin/security`, never the keyring crate. A keychain
//! item's access list names the programs that read it without a prompt, by code signature: a
//! codehead build is ad-hoc signed, so each new build was a stranger to its own items (1
//! password prompt per read). `security` is Apple-signed: its place on the list holds.
//! Other OSes: the keyring crate. 0 guard for tests here: the callers keep tests off.

use std::fmt::Write as _;
use std::io::Write;
use std::process::{Command, Stdio};

const SECURITY: &str = "/usr/bin/security";

/// `security`'s exit code for an item that is not there.
const NOT_FOUND: i32 = 44;

/// The creator code of the items `write` adds: an item without it has an older access list.
const CREATOR: &str = "cdhd";

fn macos() -> bool {
    cfg!(target_os = "macos")
}

/// The secret of (SERVICE, ACCOUNT). None: 0 item, or the owner refused the read.
pub(crate) fn read(service: &str, account: &str) -> Option<String> {
    if !macos() {
        return keyring::Entry::new(service, account)
            .and_then(|entry| entry.get_password())
            .ok();
    }

    let output = Command::new(SECURITY)
        .args(["find-generic-password", "-s", service, "-a", account, "-g"])
        .stdin(Stdio::null())
        .output()
        .ok()?;

    if !output.status.success() {
        return None;
    }

    let secret = password(&String::from_utf8_lossy(&output.stderr))?;

    // an item the keyring crate added lets only the codehead build of that day read it: the
    // owner just allowed this read, so the item moves under `security`'s name for good
    if !String::from_utf8_lossy(&output.stdout).contains(&creator_attribute()) {
        let _ = write(service, account, &secret);
    }

    Some(secret)
}

fn creator_attribute() -> String {
    format!("\"crtr\"<uint32>=\"{CREATOR}\"")
}

/// The secret in `find-generic-password -g`'s TEXT: its `password:` line holds a plain ASCII
/// secret in quotes as it is, any other one in hex first.
fn password(text: &str) -> Option<String> {
    let value = text.lines().find_map(|line| line.strip_prefix("password: "))?;

    if let Some(hex) = value.strip_prefix("0x") {
        let digits = hex.split_whitespace().next()?;

        let bytes = (0..digits.len())
            .step_by(2)
            .map(|at| {
                digits
                    .get(at..at + 2)
                    .and_then(|pair| u8::from_str_radix(pair, 16).ok())
            })
            .collect::<Option<Vec<u8>>>()?;

        return String::from_utf8(bytes).ok();
    }

    value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .map(str::to_string)
}

/// SECRET as the item (SERVICE, ACCOUNT): an old item goes first.
pub(crate) fn write(service: &str, account: &str, secret: &str) -> Result<(), String> {
    if !macos() {
        return keyring::Entry::new(service, account)
            .and_then(|entry| entry.set_password(secret))
            .map_err(|error| format!("keychain {service}/{account}: {error}"));
    }

    let line = add_line(service, account, secret)?;

    // `add -U` on an old item asks the owner to confirm the new access list: a fresh item
    // gets its list with 0 prompt
    remove_item(service, account)?;

    let mut child = Command::new(SECURITY)
        .arg("-i")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("{SECURITY}: {error}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(line.as_bytes())
            .map_err(|error| format!("{SECURITY}: {error}"))?;
    }

    let output = child
        .wait_with_output()
        .map_err(|error| format!("{SECURITY}: {error}"))?;

    if output.status.success() {
        return Ok(());
    }

    Err(format!(
        "keychain {service}/{account}: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    ))
}

/// The item (SERVICE, ACCOUNT) gone. Err: 0 such item, or the keychain refused.
pub(crate) fn delete(service: &str, account: &str) -> Result<(), String> {
    if !macos() {
        return keyring::Entry::new(service, account)
            .and_then(|entry| entry.delete_credential())
            .map_err(|error| format!("keychain {service}/{account}: {error}"));
    }

    if remove_item(service, account)? {
        return Ok(());
    }

    Err(format!("keychain {service}/{account}: 0 such item"))
}

/// `security delete-generic-password`: true: an item went, false: there was none.
fn remove_item(service: &str, account: &str) -> Result<bool, String> {
    let output = Command::new(SECURITY)
        .args(["delete-generic-password", "-s", service, "-a", account])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("{SECURITY}: {error}"))?;

    match output.status.code() {
        Some(0) => Ok(true),
        Some(NOT_FOUND) => Ok(false),
        _ => Err(format!(
            "keychain {service}/{account}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )),
    }
}

/// NAME as 1 word of a `security -i` line: in quotes, `\` before a quote and a backslash.
fn quoted(name: &str) -> Option<String> {
    let plain = !name.is_empty() && !name.chars().any(char::is_control);

    plain.then(|| format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\"")))
}

/// The `security -i` command line that adds SECRET as (SERVICE, ACCOUNT), readable by
/// `security` with 0 prompt. On stdin, never in argv: `ps` shows argv to every process. The
/// secret in hex: any text, 0 quoting.
fn add_line(service: &str, account: &str, secret: &str) -> Result<String, String> {
    let (Some(service_word), Some(account_word)) = (quoted(service), quoted(account)) else {
        return Err(format!(
            "keychain {service}/{account}: an empty name or a control character"
        ));
    };

    if secret.is_empty() {
        return Err(format!("keychain {service}/{account}: an empty secret"));
    }

    let hex = secret.bytes().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");

        hex
    });

    Ok(format!(
        "add-generic-password -s {service_word} -a {account_word} -c {CREATOR} -T {SECURITY} -X {hex}\n"
    ))
}

#[cfg(test)]
#[path = "keychain_tests.rs"]
mod tests;
