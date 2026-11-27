//! Seatbelt profile of a policy (`sandbox-exec -p`): reads allowed, writes denied, then the
//! rules (parents first: in a profile the last match wins). A proxy endpoint: outbound network
//! to localhost only.

use std::fmt::Write as _;

use super::{Network, Policy, Rule};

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
            Rule::Write => format!("(allow file-read* file-write* (subpath {quoted}))"),
            Rule::Read => format!("(allow file-read* (subpath {quoted}))\n(deny file-write* (subpath {quoted}))"),
            Rule::Protect => format!("(deny file-write* (subpath {quoted}))"),
        };

        let _ = writeln!(out, "{line}");
    }

    if let Network::Proxy(_) = policy.network {
        out.push_str(
            "(deny network-outbound)\n\
             (allow network-outbound (remote ip \"localhost:*\"))\n\
             (allow network-outbound (remote unix-socket))\n",
        );
    }

    out
}

/// TEXT as a profile string literal.
fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}
