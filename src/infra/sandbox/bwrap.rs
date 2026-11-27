//! bubblewrap arguments of a policy: the whole file system read-only, its own /dev, /proc and
//! process ids, then the rules (parents first). A proxy endpoint: its own network, loopback only.

use std::ffi::OsString;

use super::{Endpoint, Network, Policy, Rule};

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
    ]
    .map(OsString::from)
    .to_vec();

    if let Network::Proxy(Endpoint::Unix(_)) = policy.network {
        out.push("--unshare-net".into());
    }

    for (rule, path) in policy.rules() {
        let (flag, source) = match rule {
            Rule::Hide if path.is_dir() => {
                out.extend(["--tmpfs".into(), path.into_os_string()]);
                continue;
            }
            Rule::Hide => ("--ro-bind", OsString::from("/dev/null")),
            Rule::Write => ("--bind", path.clone().into_os_string()),
            Rule::Read | Rule::Protect => ("--ro-bind", path.clone().into_os_string()),
        };

        out.extend([flag.into(), source, path.into_os_string()]);
    }

    out
}
