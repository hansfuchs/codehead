//! The scan of the owner's $HOME for sockets and key files (`home::home_secrets`). A big $HOME
//! (557k dirs: 10 worktrees of a monorepo) takes about a minute: a spawn never waits for it
//! once 1 scan ran. The last scan lives in memory and on disk; an old one is used while a new
//! one runs in the background.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use super::home::{hidden_file, scan_skips};

/// How old a $HOME scan may be before a new one starts (in the background).
const SCAN_FRESH: std::time::Duration = std::time::Duration::from_secs(60);

/// Levels below a linked worktree or submodule (a `.git` file) the scan reads: their keys and
/// `.env` files lie at the top, the rest is a copy of a repo scanned elsewhere.
const WORKTREE_DEPTH: usize = 3;

type Scans = Vec<(PathBuf, std::time::Instant, Vec<PathBuf>)>;

static SCANS: std::sync::Mutex<Scans> = std::sync::Mutex::new(Vec::new());

/// 1 background scan at a time.
static SCANNING: AtomicBool = AtomicBool::new(false);

/// The owner's $HOME scanned in advance (a host's start) and then every `SCAN_FRESH` for the
/// host's life: a key saved meanwhile is hidden within a scan and a minute.
pub(crate) fn warm() {
    let home = crate::infra::config::home();

    loop {
        // a spawn's background scan runs already: 0 2nd one
        if !SCANNING.swap(true, Ordering::AcqRel) {
            rescan(&home);
            SCANNING.store(false, Ordering::Release);
        }

        std::thread::sleep(SCAN_FRESH);
    }
}

/// The last scan of HOME. Older than 2 × `SCAN_FRESH` (0 host refreshes it), or only on disk:
/// used, and a new scan starts in the background. 0 scan at all: 1 scan now.
pub(super) fn found_in(home: &Path) -> Vec<PathBuf> {
    let last = SCANS.lock().ok().and_then(|scans| {
        scans
            .iter()
            .find(|(scanned, ..)| scanned == home)
            .map(|(_, at, found)| (at.elapsed() < 2 * SCAN_FRESH, found.clone()))
    });

    if let Some((true, found)) = last {
        return found;
    }

    let Some(found) = last.map(|(_, found)| found).or_else(|| load(home)) else {
        return rescan(home);
    };

    rescan_in_background(home);
    found
}

fn rescan_in_background(home: &Path) {
    if SCANNING.swap(true, Ordering::AcqRel) {
        return;
    }

    let home = home.to_path_buf();

    let started = std::thread::Builder::new().name("home-scan".into()).spawn(move || {
        rescan(&home);
        SCANNING.store(false, Ordering::Release);
    });

    if started.is_err() {
        SCANNING.store(false, Ordering::Release);
    }
}

/// A new scan of HOME, stored in memory and on disk.
fn rescan(home: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let skips = scan_skips(home);

    scan(home, usize::MAX, &skips, &mut found);

    if let Ok(mut scans) = SCANS.lock() {
        scans.retain(|(scanned, ..)| scanned != home);
        scans.push((home.to_path_buf(), std::time::Instant::now(), found.clone()));
    }

    store(home, &found);

    found
}

/// The owner's sockets and key-named files in DIR and DEPTH levels below into FOUND. The
/// entry's own type (0 stat per file); a dir with a `.git` file: `WORKTREE_DEPTH` levels.
pub(super) fn scan(dir: &Path, depth: usize, skips: &[PathBuf], found: &mut Vec<PathBuf>) {
    let entries: Vec<(PathBuf, std::fs::FileType)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| Some((entry.path(), entry.file_type().ok()?)))
        .collect();
    let linked = entries
        .iter()
        .any(|(path, kind)| kind.is_file() && path.file_name().is_some_and(|name| name == ".git"));
    let depth = if linked { depth.min(WORKTREE_DEPTH) } else { depth };

    for (path, kind) in entries {
        if kind.is_dir() && depth > 0 && !skipped(&path, skips) {
            scan(&path, depth - 1, skips, found);
        } else if hidden_file(&path, kind) {
            found.push(path);
        }
    }
}

/// A hidden dir (SECRETS: Steam, the Trash, browser profiles) or a build tree: 0 scan inside.
fn skipped(path: &Path, skips: &[PathBuf]) -> bool {
    skips.iter().any(|skip| skip == path) || super::home::SCAN_SKIPS.iter().any(|skip| path.ends_with(skip))
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Stored {
    home: PathBuf,
    found: Vec<PathBuf>,
}

/// 1 file per $HOME (tests scan many).
fn cache_file(home: &Path) -> PathBuf {
    use std::hash::{Hash, Hasher};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();

    home.hash(&mut hasher);
    crate::engine::data_dir().join(format!("home-scan-{:016x}.json", hasher.finish()))
}

/// The last scan of HOME on disk (a scan of another $HOME: None).
fn load(home: &Path) -> Option<Vec<PathBuf>> {
    let stored: Stored = serde_json::from_slice(&std::fs::read(cache_file(home)).ok()?).ok()?;

    (stored.home == home).then_some(stored.found)
}

/// FOUND of HOME on disk, readable by the owner only: the paths of their keys.
fn store(home: &Path, found: &[PathBuf]) {
    let stored = Stored {
        home: home.to_path_buf(),
        found: found.to_vec(),
    };

    if let Ok(bytes) = serde_json::to_vec(&stored) {
        let _ = crate::engine::write_private(&cache_file(home), &bytes);
    }
}

#[cfg(test)]
#[path = "sandbox_home_scan_tests.rs"]
mod tests;
