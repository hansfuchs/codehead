//! bubblewrap arguments of a policy: the whole file system read-only, its own /dev, /proc and
//! process ids, then the rules (parents first). A proxy: its own network, loopback only.

use std::ffi::OsString;

use super::{Network, Policy, Rule};

pub(super) fn args(policy: &Policy) -> Vec<OsString> {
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
            Rule::Layered => ("--overlay-src", path.clone().into_os_string()),
            Rule::Write => ("--bind", path.clone().into_os_string()),
            Rule::Read | Rule::Protect => ("--ro-bind", path.clone().into_os_string()),
        };

        // a layer: its writes go to a tmpfs over the owner's copy
        if rule == Rule::Layered {
            out.extend([flag.into(), source, "--tmp-overlay".into(), path.into_os_string()]);
            continue;
        }

        out.extend([flag.into(), source, path.into_os_string()]);
    }

    out
}
