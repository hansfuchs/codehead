//! A container's bind mounts reach what the sandbox reaches: paths it hides or keeps read only get a mount on top.

use std::path::{Path, PathBuf};

use super::super::Rule;

/// What the sandbox does with 1 path, weakest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Access {
    Hidden,
    Read,
    Write,
}

/// The rules a container's binds follow: the sandbox's own.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Guard {
    /// The sandbox's rules, parents first (`Policy::rules`).
    pub rules: Vec<(Rule, PathBuf)>,
    /// Where a bind's source may lie besides the write paths: a container is root, `/etc` and `/run` hold secrets.
    pub roots: Vec<PathBuf>,
    /// An empty file: bound over a hidden file.
    pub empty: PathBuf,
    /// The proxy's own socket: a container may get it (it follows these rules too).
    pub own: Option<PathBuf>,
}

/// 1 mount on top of a bind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Overlay {
    /// None: a tmpfs (a hidden dir).
    pub source: Option<PathBuf>,
    pub target: String,
    pub writable: bool,
}

/// A bind as the guard lets it through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Bind {
    pub source: PathBuf,
    pub writable: bool,
    pub overlays: Vec<Overlay>,
}

impl Guard {
    /// What the sandbox does with PATH (real): the last rule on it or a parent, else read.
    pub(super) fn access(&self, path: &Path) -> Access {
        self.rules
            .iter()
            .filter(|(_, rule)| path.starts_with(rule))
            .fold(Access::Read, |_, (rule, _)| match rule {
                Rule::Hide => Access::Hidden,
                // bubblewrap layers the owner's copy, a bind would write to it
                Rule::Layered if cfg!(target_os = "linux") => Access::Read,
                Rule::Write | Rule::Layered => Access::Write,
                Rule::Read | Rule::Protect => Access::Read,
            })
    }

    /// The bind of SOURCE at TARGET (WRITABLE: asked for read + write). Err: why refused.
    pub(super) fn bind(&self, source: &Path, target: &str, writable: bool) -> Result<Bind, String> {
        let real = source
            .canonicalize()
            .map_err(|_| format!("bind {}: 0 such path on this machine", source.display()))?;
        if self.own.as_ref().is_some_and(|own| own == &real) {
            return Ok(Bind {
                source: real,
                writable: false,
                overlays: Vec::new(),
            });
        }

        self.reachable(&real)?;

        let wanted = if writable { Access::Write } else { Access::Read };
        let effective = |path: &Path| self.access(path).min(wanted);
        if effective(&real) == Access::Hidden {
            return Err(format!("bind {}: hidden in the sandbox", real.display()));
        }

        let mut inner: Vec<&PathBuf> = self
            .rules
            .iter()
            .map(|(_, path)| path)
            .filter(|path| path.starts_with(&real) && **path != real)
            .collect();

        inner.sort();
        inner.dedup();

        let overlays = inner
            .into_iter()
            .filter(|path| path.parent().is_some_and(|parent| effective(parent) != effective(path)))
            .map(|path| self.overlay(path, effective(path), &real, target))
            .collect();

        Ok(Bind {
            writable: effective(&real) == Access::Write,
            source: real,
            overlays,
        })
    }

    /// The binds of a container about to start, MOUNTS (its inspected `Mounts`), still lead where they were checked.
    /// shortcut: a swap between this check and the start passes, until the daemon takes open dirs as sources
    pub(super) fn unmoved(&self, mounts: &serde_json::Value) -> Result<(), String> {
        let binds = mounts
            .as_array()
            .into_iter()
            .flatten()
            .filter(|mount| mount["Type"] == "bind");

        for mount in binds {
            self.still(mount)?;
        }

        Ok(())
    }

    fn still(&self, mount: &serde_json::Value) -> Result<(), String> {
        let source = Path::new(mount["Source"].as_str().unwrap_or_default());
        let writable = mount["RW"].as_bool() != Some(false);

        if source.canonicalize().is_ok_and(|real| real == source) {
            return Ok(());
        }

        // a link: only to what the sandbox binds itself, 0 mount on top needed
        let bind = self.bind(source, "/", writable)?;
        if bind.writable != writable || !bind.overlays.is_empty() {
            return Err(format!("bind {}: moved since the container was made", source.display()));
        }

        Ok(())
    }

    /// REAL may be a bind's source: under a root or a write path, 0 socket (a daemon's API).
    fn reachable(&self, real: &Path) -> Result<(), String> {
        use std::os::unix::fs::FileTypeExt;

        if std::fs::metadata(real).is_ok_and(|meta| meta.file_type().is_socket()) {
            return Err(format!("bind {}: a socket", real.display()));
        }

        let written = self
            .rules
            .iter()
            .filter(|(rule, _)| matches!(rule, Rule::Write | Rule::Layered))
            .map(|(_, path)| path);
        if self.roots.iter().chain(written).any(|root| real.starts_with(root)) {
            return Ok(());
        }

        Err(format!(
            "bind {}: outside $HOME, temp and the sandbox's write paths",
            real.display()
        ))
    }

    /// The mount over PATH (ACCESS) inside the bind of SOURCE at TARGET.
    fn overlay(&self, path: &Path, access: Access, source: &Path, target: &str) -> Overlay {
        let relative = path.strip_prefix(source).unwrap_or(path);
        let target = format!("{}/{}", target.trim_end_matches('/'), relative.display());

        match access {
            Access::Hidden if path.is_dir() => Overlay {
                source: None,
                target,
                writable: false,
            },
            Access::Hidden => Overlay {
                source: Some(self.empty.clone()),
                target,
                writable: false,
            },
            Access::Read | Access::Write => Overlay {
                source: Some(path.to_path_buf()),
                target,
                writable: access == Access::Write,
            },
        }
    }
}

#[cfg(test)]
#[path = "docker_mounts_tests.rs"]
mod tests;
