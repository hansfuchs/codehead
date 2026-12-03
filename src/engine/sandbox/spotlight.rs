//! Spotlight (`mdfind`): the key-named files in $HOME's visible dirs below the walk's depth
//! (`home_scan`), from the index in about 1 s. Spotlight indexes 0 hidden dir and 0 `.env`
//! file: the walk reads those.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::home::{SCAN_SKIPS, secret_name};

/// A busy index answers in 1-2 s; a stuck `mdfind` never delays a scan longer.
const WAIT: Duration = Duration::from_secs(10);

/// The name patterns of `home::secret_name` as 1 query (`c`: any case). The rule itself
/// filters the hits (`oauth.ts` matches here, never there).
const QUERY: &str = "kMDItemFSName == \"*.pem\"c || kMDItemFSName == \"*.key\"c \
    || kMDItemFSName == \"*.pfx\"c || kMDItemFSName == \"*.p12\"c || kMDItemFSName == \"*.jks\"c \
    || kMDItemFSName == \"*.keystore\"c || kMDItemFSName == \"*.ppk\"c || kMDItemFSName == \"*.ovpn\"c \
    || kMDItemFSName == \"id_*\" || kMDItemFSName == \"*secret*\"c || kMDItemFSName == \"*oauth*\"c \
    || kMDItemFSName == \"*token\"c || kMDItemFSName == \"credentials*\"c || kMDItemFSName == \"session\"";

/// The key-named files Spotlight knows in HOME, outside SKIPS and build output. Spotlight off
/// or stuck: 0 files (the walk's results stay).
pub(super) fn key_files(home: &Path, skips: &[PathBuf]) -> Vec<PathBuf> {
    let mut command = std::process::Command::new("/usr/bin/mdfind");

    command.arg("-onlyin").arg(home).arg(QUERY);

    let Ok(finished) = crate::infra::process::run(command, None, WAIT) else {
        return Vec::new();
    };

    if !finished.success() {
        return Vec::new();
    }

    // mdfind answers with resolved paths (`/private/var/…` for `/var/…`): the walk, the skips
    // and the sandbox profile spell HOME as given
    let real = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());

    // the query matches dirs too (`packages/mcp-oauth`, `lib/session`): a dir hidden whole
    // hid its source code from the agent
    kept(&String::from_utf8_lossy(&finished.stdout), (home, &real), skips)
        .into_iter()
        .filter(|path| path.symlink_metadata().is_ok_and(|meta| meta.is_file()))
        .collect()
}

/// The paths of LISTED (1 per line) that name a key file outside SKIPS and build output, under
/// HOME's given spelling (REAL: its resolved one).
fn kept(listed: &str, (home, real): (&Path, &Path), skips: &[PathBuf]) -> Vec<PathBuf> {
    listed
        .lines()
        .map(|line| {
            let path = Path::new(line);

            path.strip_prefix(real)
                .map_or_else(|_| path.to_path_buf(), |rest| home.join(rest))
        })
        .filter(|path| secret_name(path))
        .filter(|path| !skips.iter().any(|skip| path.starts_with(skip)))
        .filter(|path| {
            !path
                .components()
                .any(|part| SCAN_SKIPS.iter().any(|skip| part.as_os_str() == *skip))
        })
        .collect()
}

#[cfg(test)]
#[path = "sandbox_spotlight_tests.rs"]
mod tests;
