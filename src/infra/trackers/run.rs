//! The external calls of the trackers: `gh`, `glab`, `curl`. 0 call in tests or the tutorial.

use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// A tracker call's deadline.
const CALL_MAX: Duration = Duration::from_secs(60);

fn blocked(name: &str) -> Option<String> {
    if crate::infra::gh::test_offline() {
        return Some(format!("{name}: 0 calls in tests"));
    }

    crate::infra::tutorial::active().map(|_| format!("tutorial: 0 {name} calls"))
}

/// `gh ARGS` in DIR: its stdout.
pub(super) fn gh(dir: &Path, args: &[&str]) -> Result<String, String> {
    crate::infra::gh::in_dir(Some(dir), args, None)
}

/// `glab ARGS` in DIR: its stdout.
pub(super) fn glab(dir: &Path, args: &[&str]) -> Result<String, String> {
    if let Some(why) = blocked("glab") {
        return Err(why);
    }

    let mut command = Command::new("glab");

    command.args(args).current_dir(dir);
    crate::infra::process::run(command, None, CALL_MAX)
        .map_err(|error| format!("glab: {error}"))?
        .text("glab", CALL_MAX)
}

/// POST BODY (JSON) to URL with header HEADER (`Name: value`, a secret): the response text.
/// The header goes through a 0600 file, never the command line.
pub(super) fn post(url: &str, header: &str, body: &str) -> Result<String, String> {
    if let Some(why) = blocked("curl") {
        return Err(why);
    }

    let file = header_file(header)?;
    let mut command = Command::new("curl");

    command
        .args(["--silent", "--show-error", "--fail-with-body", "--max-time", "60"])
        .args(["-H", "Content-Type: application/json"])
        .arg("-H")
        .arg(format!("@{}", file.display()))
        .args(["--data-binary", "@-", url]);

    let result = crate::infra::process::run(command, Some(body.as_bytes()), CALL_MAX)
        .map_err(|error| format!("curl: {error}"))
        .and_then(|finished| finished.text("curl", CALL_MAX));

    let _ = std::fs::remove_file(file);

    result
}

/// GET URL into DEST with header HEADER (None: 0 header). Err: the download failed.
pub(super) fn download(url: &str, header: Option<&str>, dest: &Path) -> Result<(), String> {
    if let Some(why) = blocked("curl") {
        return Err(why);
    }

    let file = header.map(header_file).transpose()?;
    let mut command = Command::new("curl");

    command
        .args(["--silent", "--show-error", "--fail", "--location", "--max-time", "60"])
        .args(["--max-filesize", "20000000", "-o"])
        .arg(dest)
        .arg(url);

    if let Some(file) = &file {
        command.arg("-H").arg(format!("@{}", file.display()));
    }

    let result = crate::infra::process::run(command, None, CALL_MAX)
        .map_err(|error| format!("curl: {error}"))
        .and_then(|finished| finished.text("curl", CALL_MAX).map(|_| ()));

    if let Some(file) = file {
        let _ = std::fs::remove_file(file);
    }

    result
}

fn header_file(header: &str) -> Result<PathBuf, String> {
    let path = crate::engine::host_temp(&format!("tracker-header-{}", crate::engine::new_id()))?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .map_err(|error| format!("header file: {error}"))?;

    writeln!(file, "{header}").map_err(|error| format!("header file: {error}"))?;

    Ok(path)
}
