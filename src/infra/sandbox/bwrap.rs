//! bubblewrap arguments of a policy: the whole file system read-only, its own /dev, /proc and
//! process ids, then the rules (parents first). A proxy: its own network, loopback only.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use super::{Network, Policy, Rule};

pub(super) fn args(policy: &Policy) -> Vec<OsString> {
    let mountinfo = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();

    args_on(policy, &mounts(&mountinfo), overlays())
}

/// Does this machine's bwrap take `--overlay-src` (0.10 on; Ubuntu 24.04 ships 0.9), and can its
/// kernel mount an overlay.
fn overlays() -> bool {
    static OVERLAYS: OnceLock<bool> = OnceLock::new();

    *OVERLAYS.get_or_init(|| {
        let Some(bwrap) = crate::infra::paths::which("bwrap") else {
            return false;
        };

        let takes = Command::new(bwrap)
            .arg("--version")
            .output()
            .is_ok_and(|out| takes_overlays(&String::from_utf8_lossy(&out.stdout)));

        takes && kernel_overlays()
    })
}

/// The running kernel has overlayfs built in, loaded, or as a module on disk. A kernel upgraded
/// under a running system lost its own modules dir: every bwrap overlay then fails with ENODEV.
fn kernel_overlays() -> bool {
    let filesystems = std::fs::read_to_string("/proc/filesystems").unwrap_or_default();
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let module = Path::new("/lib/modules")
        .join(release.trim())
        .join("kernel/fs/overlayfs");

    lists_overlay(&filesystems) || module.is_dir()
}

/// FILESYSTEMS (`/proc/filesystems`) names overlay.
fn lists_overlay(filesystems: &str) -> bool {
    filesystems
        .lines()
        .any(|line| line.split_whitespace().last() == Some("overlay"))
}

/// VERSION (`bubblewrap 0.9.0`) is 0.10 or newer.
fn takes_overlays(version: &str) -> bool {
    let numbers: Vec<u32> = version
        .split_whitespace()
        .last()
        .unwrap_or_default()
        .split('.')
        .filter_map(|part| part.parse().ok())
        .collect();

    numbers.as_slice() >= [0, 10].as_slice()
}

/// `args` where MOUNTS (`mounts`) are mounted already. OVERLAYS: bwrap takes `--overlay-src`.
fn args_on(policy: &Policy, mounts: &[Mount], overlays: bool) -> Vec<OsString> {
    let mut out: Vec<OsString> = [
        "--ro-bind",
        "/",
        "/",
        "--dev",
        "/dev",
        "--unshare-pid",
        "--proc",
        "/proc",
        // 0 TIOCSTI into a terminal outside; 0 process left once the host ends; 0 shared
        // memory or semaphores with the owner's processes; 0 capability, also as root inside
        "--new-session",
        "--die-with-parent",
        "--unshare-ipc",
        "--unshare-uts",
        "--cap-drop",
        "ALL",
    ]
    .map(OsString::from)
    .to_vec();

    // any proxy: a network of its own (a proxy that did not start: 0 network)
    if let Network::Proxy(_) = policy.network {
        out.push("--unshare-net".into());
    }

    for (rule, path) in policy.rules() {
        let (flag, source) = match rule {
            Rule::Hide if path.is_dir() => {
                out.extend(["--tmpfs".into(), path.into_os_string()]);
                continue;
            }
            Rule::Hide => ("--ro-bind", OsString::from("/dev/null")),
            // an overlay can not be the lower dir of another: a layer of an outer bwrap (this
            // runs in a sandbox) takes the writes for both, any other overlay stays read only.
            // A bwrap without overlays: a plain write, as in Seatbelt
            Rule::Layered => match (overlay_at(mounts, &path), overlays) {
                (Some(true), _) | (None, false) => ("--bind", path.clone().into_os_string()),
                (Some(false), _) => ("--ro-bind", path.clone().into_os_string()),
                (None, true) => ("--overlay-src", path.clone().into_os_string()),
            },
            Rule::Write => ("--bind", path.clone().into_os_string()),
            Rule::Read | Rule::Protect => ("--ro-bind", path.clone().into_os_string()),
        };

        // a layer: its writes go to a tmpfs over the owner's copy
        if flag == "--overlay-src" {
            out.extend([flag.into(), source, "--tmp-overlay".into(), path.into_os_string()]);
            continue;
        }

        out.extend([flag.into(), source, path.into_os_string()]);
    }

    out
}

/// 1 mount: its point, and Some(an outer bwrap made it) for an overlay (None: another fs).
type Mount = (PathBuf, Option<bool>);

/// The mounts in MOUNTINFO (`/proc/self/mountinfo`), in its order: each point, and for an overlay
/// whether an outer bwrap made it (`--tmp-overlay`: its upper dir on bwrap's own tmpfs).
fn mounts(mountinfo: &str) -> Vec<Mount> {
    mountinfo
        .lines()
        .filter_map(|line| {
            let (mount, fs) = line.split_once(" - ")?;
            let point = mount.split(' ').nth(4)?;
            let mut fields = fs.split(' ');
            let overlay = fields.next()? == "overlay";
            let options = fields.nth(1).unwrap_or_default();
            let outer = options
                .split(',')
                .any(|option| option.starts_with("upperdir=/tmp-overlay-upper-"));

            Some((PathBuf::from(unescape(point)), overlay.then_some(outer)))
        })
        .collect()
}

/// The mount PATH lives on: the longest point above it, the last of equal ones (the kernel shows
/// the last mount on a point). Some(outer): an overlay; None: another fs, or 0 mount known.
fn overlay_at(mounts: &[Mount], path: &Path) -> Option<bool> {
    mounts
        .iter()
        // a container's root fs is an overlay too: the layers below it keep their own overlay
        .filter(|(point, _)| point.as_os_str() != "/" && path.starts_with(point))
        .fold(None::<&Mount>, |best, mount| match best {
            Some(best) if best.0.as_os_str().len() > mount.0.as_os_str().len() => Some(best),
            _ => Some(mount),
        })
        .and_then(|(_, overlay)| *overlay)
}

/// A mountinfo field: `\040` (space) and its kin back to their bytes.
fn unescape(field: &str) -> String {
    let mut out = String::new();
    let mut rest = field;

    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        let code = rest
            .get(at + 1..at + 4)
            .and_then(|digits| u8::from_str_radix(digits, 8).ok());

        if let Some(byte) = code {
            out.push(char::from(byte));
            rest = &rest[at + 4..];
        } else {
            out.push('\\');
            rest = &rest[at + 1..];
        }
    }

    out.push_str(rest);
    out
}

// bwrap: Linux only (macOS paths canonicalize to /private, other mounts)
#[cfg(all(test, target_os = "linux"))]
#[path = "bwrap_tests.rs"]
mod tests;
