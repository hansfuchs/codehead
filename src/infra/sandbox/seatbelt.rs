//! Seatbelt profile of a policy (`sandbox-exec -p`): reads allowed, writes denied, then the
//! rules (parents first: in a profile the last match wins). 0 Apple Event, 0 Launch Services
//! open. A proxy endpoint: outbound network to the proxy's port only.

use std::fmt::Write as _;

use super::{Endpoint, Network, Policy, Rule};

pub(super) fn profile(policy: &Policy) -> String {
    let mut out = String::from(
        "(version 1)\n(allow default)\n(deny file-write*)\n\
         (allow file-write* (literal \"/dev/null\") (literal \"/dev/zero\") (literal \"/dev/dtracehelper\") \
         (regex #\"^/dev/tty\") (regex #\"^/dev/fd/\"))\n",
    );

    for (rule, path) in policy.rules() {
        let quoted = quote(&path.display().to_string());

        let line = match rule {
            Rule::Hide => format!("(deny file-read* file-write* (subpath {quoted}))"),
            Rule::Write | Rule::Layered => format!("(allow file-read* file-write* (subpath {quoted}))"),
            Rule::Read => format!("(allow file-read* (subpath {quoted}))\n(deny file-write* (subpath {quoted}))"),
            Rule::Protect => format!("(deny file-write* (subpath {quoted}))"),
        };

        let _ = writeln!(out, "{line}");
    }

    // other apps run outside the sandbox: 0 Apple Event (`osascript … do script`), 0 Launch
    // Services open (`open x.command`)
    out.push_str("(deny appleevent-send)\n(deny lsopen)\n");

    // strict: the proxy's port only (another localhost service would be a way around it)
    if let Network::Proxy(endpoint) = &policy.network {
        let port = match endpoint {
            Endpoint::Tcp(port) => port.to_string(),
            Endpoint::Unix(_) => "0".into(),
        };

        let _ = write!(
            out,
            "(deny network-outbound)\n\
             (allow network-outbound (remote ip \"localhost:{port}\"))\n\
             (allow network-outbound (remote unix-socket))\n"
        );
    }

    out
}

/// TEXT as a profile string literal.
fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}
