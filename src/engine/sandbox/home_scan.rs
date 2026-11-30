//! The scan of the owner's $HOME for sockets and key files (`home::home_secrets`). A walk of
//! every dir took a minute (557k dirs: 30 copies of a monorepo), so the walk stays where keys
//! lie: hidden dirs (0 Spotlight there) whole, visible dirs and git repos their top levels, 0
//! build output. Spotlight (`mdfind`) finds the key-named files deeper in visible dirs. The last
//! scan lives in memory and on disk; an old one is used while a new one runs in the background.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use super::home::{hidden_file, scan_skips};

/// How old a $HOME scan may be before a new one starts (in the background).
const SCAN_FRESH: std::time::Duration = std::time::Duration::from_secs(60);

/// Levels below a git repo's root (a `.git` dir or file) the walk reads: its `.env` files and
/// keys lie at the top, the rest is source code.
const REPO_DEPTH: usize = 3;

/// Levels below a visible dir of $HOME (`projects`, `Downloads`) the walk reads: Spotlight
/// indexes the rest.
const VISIBLE_DEPTH: usize = 3;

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

/// HOME has a scan in memory or on disk: a spawn waits 0 for it.
pub(crate) fn scanned(home: &Path) -> bool {
    in_memory(home).is_some() || cache_file(home).is_file()
}

/// HOME scanned now unless a scan of it is in memory or on disk (the host's 1st spawn shows
/// `scanning…` meanwhile).
pub(crate) fn scan_now(home: &Path) {
    let _ = found_in(home);
}

/// The last scan of HOME. Older than 2 × `SCAN_FRESH` (0 host refreshes it), or only on disk:
/// used, and a new scan starts in the background. 0 scan at all: 1 scan now.
pub(super) fn found_in(home: &Path) -> Vec<PathBuf> {
    let last = in_memory(home);

    if let Some((true, found)) = last {
        return found;
    }

    let Some(found) = last.map(|(_, found)| found).or_else(|| load(home)) else {
        return wait_or_rescan(home);
    };

    rescan_in_background(home);
    found
}

/// The scan of HOME in memory: (fresh, found).
fn in_memory(home: &Path) -> Option<(bool, Vec<PathBuf>)> {
    SCANS.lock().ok().and_then(|scans| {
        scans
            .iter()
            .find(|(scanned, ..)| scanned == home)
            .map(|(_, at, found)| (at.elapsed() < 2 * SCAN_FRESH, found.clone()))
    })
}

/// 0 scan of HOME anywhere: the running one's result (the host's `warm` at its start), else 1
/// scan now. 0 2nd walk of the same $HOME at once.
fn wait_or_rescan(home: &Path) -> Vec<PathBuf> {
    while SCANNING.load(Ordering::Acquire) {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }

    in_memory(home).map_or_else(|| rescan(home), |(_, found)| found)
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

    walk_home(home, &skips, &mut found);
    #[cfg(target_os = "macos")]
    found.extend(super::spotlight::key_files(home, &skips));

    found.sort();
    found.dedup();

    if let Ok(mut scans) = SCANS.lock() {
        scans.retain(|(scanned, ..)| scanned != home);
        scans.push((home.to_path_buf(), std::time::Instant::now(), found.clone()));
    }

    store(home, &found);

    found
}

/// HOME's sockets and key-named files into FOUND: a hidden dir (`.config`, `.local`) all levels
/// (Spotlight skips it), a visible one `VISIBLE_DEPTH` levels.
pub(super) fn walk_home(home: &Path, skips: &[PathBuf], found: &mut Vec<PathBuf>) {
    for (path, kind) in entries(home) {
        let hidden_dir = path
            .file_name()
            .is_some_and(|name| name.as_encoded_bytes().starts_with(b"."));
        let depth = if hidden_dir { usize::MAX } else { VISIBLE_DEPTH };

        if kind.is_dir() && !skipped(&path, skips) {
            scan(&path, depth, false, skips, found);
        } else if hidden_file(&path, kind) {
            found.push(path);
        }
    }
}

/// The owner's sockets and key-named files in DIR and DEPTH levels below into FOUND. The
/// entry's own type (0 stat per file); a git repo's root: `REPO_DEPTH` levels from there. A
/// repo inside a repo (a Claude Code worktree in `.claude/worktrees`) keeps the outer depth: 1 reset
/// per nested worktree once read 30 of them 3 levels deep.
pub(super) fn scan(dir: &Path, depth: usize, in_repo: bool, skips: &[PathBuf], found: &mut Vec<PathBuf>) {
    let entries = entries(dir);
    let root = !in_repo
        && entries
            .iter()
            .any(|(path, _)| path.file_name().is_some_and(|name| name == ".git"));
    let depth = if root { REPO_DEPTH } else { depth };

    for (path, kind) in entries {
        if kind.is_dir() && depth > 0 && !skipped(&path, skips) {
            scan(&path, depth - 1, in_repo || root, skips, found);
        } else if hidden_file(&path, kind) {
            found.push(path);
        }
    }
}

/// DIR's entries with their own type (0 stat).
fn entries(dir: &Path) -> Vec<(PathBuf, std::fs::FileType)> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| Some((entry.path(), entry.file_type().ok()?)))
        .collect()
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
