//! A harness command that mints a token (`claude setup-token`) runs on the owner's terminal
//! under `script`: the owner sees its screen and types into it (a code to paste), `script` keeps
//! a copy of the output, codehead reads the token from it. The copy lives in the host's temp dir
//! (0700, hidden from every sandbox) and is gone right after.

use std::path::Path;

/// COMMAND's token, printed between MARKS. Err: the command failed or printed 0 token.
pub(super) fn run(command: &[&str], marks: (&str, &str)) -> Result<String, String> {
    let file = crate::engine::host_temp(&format!("login-{}", std::process::id()))?;
    let args = script_args(std::env::consts::OS, &file, command);
    let status = std::process::Command::new("script").args(&args).status();
    let output = std::fs::read(&file).unwrap_or_default();

    let _ = std::fs::remove_file(&file);
    let status = status.map_err(|error| format!("script: {error}"))?;

    if !status.success() {
        return Err(format!("`{}` ended with {status}", command.join(" ")));
    }

    token_in(&String::from_utf8_lossy(&output), marks).ok_or_else(|| format!("`{}` printed 0 token", command.join(" ")))
}

/// `script`'s arguments on OS: COMMAND on the terminal, its output copied into FILE.
pub(super) fn script_args(os: &str, file: &Path, command: &[&str]) -> Vec<String> {
    let file = file.display().to_string();

    if os == "macos" {
        // BSD script: script [-q] file command…
        let mut args = vec!["-q".to_string(), file];

        args.extend(command.iter().map(|word| (*word).to_string()));
        return args;
    }

    // util-linux script: 1 shell line, its exit code (-e)
    vec!["-q".into(), "-e".into(), "-c".into(), command.join(" "), file]
}

/// The token in the terminal output TEXT, between MARKS: the last one (a screen redraws), its
/// wrapped lines joined. None: 0 token there.
pub(super) fn token_in(text: &str, marks: (&str, &str)) -> Option<String> {
    let plain = strip_escapes(text);
    let after = &plain[plain.rfind(marks.0)? + marks.0.len()..];

    // the token starts after the line of the 1st mark (`(valid for 1 year):`)
    let after = &after[after.find('\n')? + 1..];
    let end = after.find(marks.1).unwrap_or(after.len());

    let token: String = after[..end]
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    let plausible = token.len() >= 20
        && token
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.'));

    plausible.then_some(token)
}

/// TEXT without terminal escapes (CSI, OSC, 2-byte ones) and carriage returns.
pub(super) fn strip_escapes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();

    while let Some(character) = chars.next() {
        match character {
            '\u{1b}' => skip_escape(&mut chars),
            '\r' => {}
            other => out.push(other),
        }
    }

    out
}

type Chars<'text> = std::iter::Peekable<std::str::Chars<'text>>;

fn skip_escape(chars: &mut Chars<'_>) {
    match chars.next() {
        // CSI: parameters, then 1 final byte in @..~
        Some('[') => {
            let _ = chars.find(|character| ('@'..='~').contains(character));
        }
        Some(']') => skip_osc(chars),
        _ => {}
    }
}

/// OSC: up to BEL or ESC \.
fn skip_osc(chars: &mut Chars<'_>) {
    while let Some(character) = chars.next() {
        let end = character == '\u{7}' || (character == '\u{1b}' && chars.next_if_eq(&'\\').is_some());

        if end {
            return;
        }
    }
}

#[cfg(test)]
#[path = "logins_mint_tests.rs"]
mod tests;
