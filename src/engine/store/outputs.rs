//! What a thread keeps next to its log, 0600, gone with the thread: whole outputs, patches, pictures.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use super::output_cap::cut_middle;
use super::{OUTPUT_CAP, cap_output, thread_dir};

const MEGABYTE: usize = 1024 * 1024;
/// Over this, an output keeps its first 1 MB and its last 9 MB.
const OUTPUT_MAX: usize = 10 * MEGABYTE;
/// Whole outputs of 1 thread: over this the oldest go.
const THREAD_MAX: u64 = 500 * MEGABYTE as u64;

/// Tokens by their known formats, and the values of private key blocks.
static SECRETS: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?x)
        \b(github_pat_|glpat-|sk-ant-|sk-proj-|xox[abprs]-|lin_api_)[A-Za-z0-9_\-]{12,}
        | \b(gh[pousr]_|[sr]k_live_|npm_|hf_|vcp_)[A-Za-z0-9]{20,}
        | \b(AKIA|ASIA|AIza)[A-Za-z0-9_\-]{16,}
        | \b(eyJ[A-Za-z0-9_\-]{6})[A-Za-z0-9_\-]+\.[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]+
        | (-----BEGIN\ [A-Z\ ]*PRIVATE\ KEY-----)
          (?:(?s:.*?)-----END\ [A-Z\ ]*PRIVATE\ KEY-----|[A-Za-z0-9+/=:,\s\\\-]+)",
    )
    .ok()
});

/// TEXT with the known tokens in it masked: their kind stays (`ghp_…`).
pub(crate) fn mask(text: &str) -> String {
    SECRETS.as_ref().map_or_else(
        || text.to_string(),
        |known| known.replace_all(text, "$1$2$3$4$5…").into_owned(),
    )
}

pub(super) fn dir(thread: &str) -> PathBuf {
    thread_dir(thread).join("outputs")
}

/// The kept file NAME of THREAD. NAME comes from an agent's harness: 0 way out of the folder.
pub(crate) fn path(thread: &str, name: &str) -> PathBuf {
    let safe = |letter: char| letter.is_ascii_alphanumeric() || "-_.".contains(letter);

    dir(thread).join(name.replace(|letter| !safe(letter), "_").trim_start_matches('.'))
}

pub(crate) fn whole_name(call: &str) -> String {
    format!("{call}.txt")
}

/// BYTES as the file NAME of THREAD.
pub(crate) fn write(thread: &str, name: &str, bytes: &[u8]) -> Result<(), String> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};

    let path = path(thread, name);
    let failed = |error: std::io::Error| format!("{}: {error}", path.display());

    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir(thread))
        .map_err(failed)?;

    let mut file = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(&path)
        .map_err(failed)?;

    file.write_all(bytes).map_err(failed)
}

/// OUTPUT of CALL as the log gets it, its tokens masked. A cut one is kept whole on the disk.
pub(crate) fn keep(thread: &str, call: &str, output: &str) -> String {
    let output = mask(output);
    if output.len() <= OUTPUT_CAP {
        return output;
    }

    let whole = if output.len() > OUTPUT_MAX {
        cut_middle(&output, MEGABYTE, OUTPUT_MAX - MEGABYTE)
    } else {
        output.clone()
    };

    match write(thread, &whole_name(call), whole.as_bytes()) {
        Ok(()) => prune(&dir(thread), THREAD_MAX),
        Err(error) => eprintln!("output: {error}"),
    }

    cap_output(output)
}

/// The oldest whole outputs in DIR go until it holds MAX bytes. Patches stay.
fn prune(dir: &Path, max: u64) {
    let mut kept: Vec<(std::time::SystemTime, u64, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "txt"))
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;

            Some((meta.modified().ok()?, meta.len(), entry.path()))
        })
        .collect();

    let mut total: u64 = kept.iter().map(|(_, size, _)| size).sum();

    kept.sort();

    for (_, size, path) in kept {
        if total <= max {
            return;
        }

        total -= size;
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
#[path = "outputs_tests.rs"]
mod tests;
