//! The OS keychain. macOS: through `security`, as each new ad-hoc signed codehead build would prompt per read.

use std::fmt::Write as _;
use std::io::Write;
use std::process::{Command, Stdio};

const SECURITY: &str = "/usr/bin/security";

/// `security`'s exit code for an item that is not there.
const NOT_FOUND: i32 = 44;

/// `security -i` reads lines of at most this many bytes: the rest would be a command of its own.
const LINE_MAX: usize = 4095;

/// The most bytes of a secret in 1 item (hex doubles them on the line).
const PART: usize = 1500;

/// A long secret's item holds this and the number of its parts, in items named `<account>#1` on.
const PARTS: &str = "codehead-parts:";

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

    let head = read_item(service, account)?;
    let Some(count) = head.strip_prefix(PARTS) else {
        return Some(head);
    };

    (1..=count.parse::<usize>().ok()?)
        .map(|at| read_item(service, &part_name(account, at)))
        .collect()
}

fn part_name(account: &str, at: usize) -> String {
    format!("{account}#{at}")
}

fn read_item(service: &str, account: &str) -> Option<String> {
    let output = Command::new(SECURITY)
        .args(["find-generic-password", "-s", service, "-a", account, "-g"])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }

    let secret = password(&String::from_utf8_lossy(&output.stderr))?;

    // an item the keyring crate added lets only that codehead build read it: move it under `security`'s name
    if !String::from_utf8_lossy(&output.stdout).contains(&creator_attribute()) {
        let _ = write(service, account, &secret);
    }

    Some(secret)
}

fn creator_attribute() -> String {
    format!("\"crtr\"<uint32>=\"{CREATOR}\"")
}

/// The secret in `find-generic-password -g`'s TEXT: plain ASCII is in quotes, any other secret in hex first.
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

    let items = items(account, secret);

    // a name or a secret `security` cannot take: known before an old item goes
    for (name, text) in &items {
        add_line(service, name, text)?;
    }

    for (name, text) in &items {
        write_item(service, name, text)?;
    }

    remove_parts(service, account, items.len());

    Ok(())
}

/// The items (account, text) that hold SECRET: 1, or its parts and then the item that counts them.
fn items(account: &str, secret: &str) -> Vec<(String, String)> {
    if secret.len() <= PART {
        return vec![(account.to_string(), secret.to_string())];
    }

    let mut items = Vec::new();
    let mut rest = secret;

    while !rest.is_empty() {
        let (part, after) = rest.split_at(rest.floor_char_boundary(PART));

        items.push((part_name(account, items.len() + 1), part.to_string()));
        rest = after;
    }

    items.push((account.to_string(), format!("{PARTS}{}", items.len())));

    items
}

/// The parts of ACCOUNT's secret from number FIRST on, left by a longer one.
fn remove_parts(service: &str, account: &str, first: usize) {
    let mut at = first;

    while remove_item(service, &part_name(account, at)) == Ok(true) {
        at += 1;
    }
}

fn write_item(service: &str, account: &str, secret: &str) -> Result<(), String> {
    let line = add_line(service, account, secret)?;

    // `add -U` on an old item asks the owner to confirm the new access list: a fresh item gets it with 0 prompt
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
        remove_parts(service, account, 1);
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

/// The `security -i` line that adds SECRET: on stdin, never in argv (`ps` shows it); in hex: any text, 0 quoting.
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

    let line =
        format!("add-generic-password -s {service_word} -a {account_word} -c {CREATOR} -T {SECURITY} -X {hex}\n");
    if line.len() > LINE_MAX {
        return Err(format!("keychain {service}/{account}: too long for {SECURITY}"));
    }

    Ok(line)
}

#[cfg(test)]
#[path = "keychain_tests.rs"]
mod tests;
