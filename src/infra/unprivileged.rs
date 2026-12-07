//! Copies of the setuid tools agents run (`ps`, `top`) without the setuid bit. macOS refuses
//! the exec of a setuid binary inside Seatbelt (`operation not permitted: ps`): a repo's lock
//! script, a test runner's process check fails. The copy runs as the owner and sees the
//! process list the sandbox sees already: 0 new power.

use std::path::{Path, PathBuf};

/// The setuid tools a copy replaces on the agents' PATH: name, system path, a quick run that
/// shows the copy works.
const TOOLS: [(&str, &str, &[&str]); 2] = [
    ("ps", "/bin/ps", &["-o", "pid=", "-p", "1"]),
    ("top", "/usr/bin/top", &["-l", "1", "-n", "0"]),
];

/// The system paths of `TOOLS`: a script that calls `/bin/ps` by its path skips the copy on
/// PATH. Seatbelt starts these outside the sandbox (`seatbelt::profile`).
pub(crate) fn system_paths() -> impl Iterator<Item = &'static str> {
    TOOLS.into_iter().map(|(_, system, _)| system)
}

/// The copies of `TOOLS` in DIR (a build dir, first on the agents' PATH). A tool without the
/// setuid bit (Linux) or a copy that fails: 0 copy, the system one runs.
pub(crate) fn copy_into(dir: &Path) {
    for (name, system, probe) in TOOLS {
        copy_one(Path::new(system), &dir.join(name), probe);
    }
}

/// SOURCE (setuid) → TARGET, signed again: a copied Apple binary keeps a signature macOS
/// refuses outside its path (SIGKILL at exec), an ad-hoc one runs. Some macOS versions kill
/// the ad-hoc copy too (an arm64e binary outside Apple's signature): TARGET with PROBE fails →
/// 0 copy.
pub(crate) fn copy_one(source: &Path, target: &Path, probe: &[&str]) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;

    let mode = std::fs::metadata(source).ok()?.permissions().mode();

    if mode & 0o4000 == 0 {
        return None;
    }

    std::fs::copy(source, target).ok()?;

    let plain = std::fs::set_permissions(target, std::fs::Permissions::from_mode(0o755)).is_ok();

    if plain && signed(target) && runs(target, probe) {
        return Some(target.to_path_buf());
    }

    let _ = std::fs::remove_file(target);

    None
}

/// TARGET with PROBE ends well and prints: the OS let the copy run.
fn runs(target: &Path, probe: &[&str]) -> bool {
    let mut command = std::process::Command::new(target);

    command.args(probe);

    crate::infra::process::run(command, None, std::time::Duration::from_secs(10))
        .is_ok_and(|finished| finished.success() && !finished.stdout.is_empty())
}

/// TARGET signed ad hoc. Elsewhere than macOS: 0 signature needed.
fn signed(target: &Path) -> bool {
    if !cfg!(target_os = "macos") {
        return true;
    }

    std::process::Command::new("/usr/bin/codesign")
        .args(["--sign", "-", "--force"])
        .arg(target)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(test)]
#[path = "unprivileged_tests.rs"]
mod tests;
