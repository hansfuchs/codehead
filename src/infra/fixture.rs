//! Test fixtures of every layer: a fresh temp dir, a shell script that must pass.

use std::path::{Path, PathBuf};

/// `<temp>/codehead-<TAG>-<pid>`, empty (a run before left it behind: gone first).
pub(crate) fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// SCRIPT in DIR with a git identity and 0 guards of codehead's own git: its stdout. Panics with
/// its stderr when it fails.
pub(crate) fn sh(dir: &Path, script: &str) -> String {
    let out = std::process::Command::new("sh")
        .args(["-c", script])
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .env_remove("GIT_CONFIG_PARAMETERS")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "{script}: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// COUNT pseudo-random strings (a fixed seed: a failure repeats), made of the bytes and words
/// a parser meets: the fuzz input of a property test.
pub(crate) fn random_texts(count: usize, pieces: &[&str]) -> Vec<String> {
    let mut random = Random::default();
    let mut next = move || random.next();

    (0..count)
        .map(|_| {
            let parts = next() % 12;

            (0..parts)
                .map(|_| match next() % 4 {
                    0 => char::from_u32((next() % 0x2FF) as u32).unwrap_or('?').to_string(),
                    _ => pieces[(next() as usize) % pieces.len()].to_string(),
                })
                .collect()
        })
        .collect()
}

/// A pseudo-random sequence (xorshift64, a fixed seed): a failed property test repeats.
pub(crate) struct Random(u64);

impl Default for Random {
    fn default() -> Self {
        Random(0x9E37_79B9_7F4A_7C15)
    }
}

impl Random {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A number below COUNT.
    pub(crate) fn below(&mut self, count: usize) -> usize {
        usize::try_from(self.next() % count as u64).unwrap_or_default()
    }

    /// 1 of ITEMS.
    pub(crate) fn pick<'item, Item: ?Sized>(&mut self, items: &[&'item Item]) -> &'item Item {
        items[self.below(items.len())]
    }
}

/// A copy of PROGRAM (an absolute path: `/bin/sleep`) in a temp dir of TAG: macOS hides the
/// environment of Apple's own binaries; an ad-hoc signature makes the copy 0 platform binary
/// (macOS kills a copied shell with the Apple one).
pub(crate) fn own_copy(tag: &str, program: &str) -> PathBuf {
    let source = Path::new(program);
    let copy = temp_dir(tag).join(source.file_name().unwrap());

    std::fs::copy(source, &copy).unwrap();

    if cfg!(target_os = "macos") {
        let _ = std::process::Command::new("codesign")
            .args(["-f", "-s", "-"])
            .arg(&copy)
            .stderr(std::process::Stdio::null())
            .status();
    }

    copy
}
