/// PATH with `~` for the owner's home (a whole leading component: `/home/adam` stays for a
/// home `/home/ada`).
pub(crate) fn tilde(path: impl AsRef<std::path::Path>) -> String {
    let path = path.as_ref();
    let home = crate::infra::config::home();

    match path.strip_prefix(&home) {
        Ok(rest) if home.as_os_str().is_empty() => rest.display().to_string(),
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

/// BIN is on $PATH (or an absolute path to a file).
pub(crate) fn on_path(bin: &str) -> bool {
    which(bin).is_some()
}

/// BIN as a program to run: an absolute path that is a file, else the 1st dir of $PATH that holds
/// it. The 1 `which` of codehead.
pub(crate) fn which(bin: &str) -> Option<std::path::PathBuf> {
    let path = std::path::Path::new(bin);

    if path.is_absolute() {
        return path.is_file().then(|| path.to_path_buf());
    }

    let dirs = std::env::var_os("PATH")?;

    std::env::split_paths(&dirs)
        .map(|dir| dir.join(bin))
        .find(|candidate| candidate.is_file())
}

/// The scratch dirs' parent in the run dir: hidden in every sandbox (a side job's answer there).
pub(crate) const SCRATCH: &str = "scratch";

/// A new dir of its own (0700) in codehead's private run dir, gone when dropped (an early
/// return or a panic too). Never the shared temp dir: every agent writes there, a report or an
/// answer in it could be swapped before codehead reads it.
pub(crate) struct Scratch(std::path::PathBuf);

impl Scratch {
    pub(crate) fn new(tag: &str) -> std::io::Result<Self> {
        use std::os::unix::fs::DirBuilderExt;

        // the run dir checked first: this user's, 0700 (a /tmp fallback another user made: refused)
        let base = crate::engine::ensure_run_dir()
            .map_err(std::io::Error::other)?
            .join(SCRATCH);
        let dir = base.join(format!("{tag}-{}", crate::engine::new_id()));

        std::fs::create_dir_all(&base)?;

        // 1 level, 0700: an existing dir (made by someone else) fails
        std::fs::DirBuilder::new().mode(0o700).create(&dir)?;

        Ok(Self(dir))
    }
}

impl std::ops::Deref for Scratch {
    type Target = std::path::Path;

    fn deref(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
