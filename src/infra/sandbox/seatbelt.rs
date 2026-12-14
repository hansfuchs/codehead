//! Seatbelt profile of a policy (`sandbox-exec -p`): reads allowed, writes denied, then the
//! rules (parents first: in a profile the last match wins). 0 Apple Event, 0 Launch Services
//! open. A proxy endpoint: outbound network to the proxy's port only.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::PathBuf;

use super::{Endpoint, Network, Policy, Rule};

/// The setuid tools agents and their tests run (a lock script's process check, local CI's CPU
/// sampling): by name or by path, the system binary.
const SETUID_TOOLS: [&str; 2] = ["/bin/ps", "/usr/bin/top"];

pub(super) fn profile(policy: &Policy) -> String {
    let mut out = String::from(
        "(version 1)\n(allow default)\n(deny file-write*)\n\
         (allow file-write* (literal \"/dev/null\") (literal \"/dev/zero\") (literal \"/dev/dtracehelper\") \
         (regex #\"^/dev/tty\") (regex #\"^/dev/fd/\"))\n",
    );

    let rules = policy.rules();

    for (rule, path) in &rules {
        let _ = writeln!(
            out,
            "{}",
            line(*rule, &format!("subpath {}", quote(&path.display().to_string())))
        );
    }

    // after the paths: a scratchpad of a hidden folder lies in the written temp dir
    for (rule, pattern) in &policy.patterns {
        let _ = writeln!(out, "{}", line(*rule, &format!("regex #\"{pattern}\"")));
    }

    // the pinned dirs (bwrap: mount points) stay where they are: a rename or rmdir of the dir
    // itself fails, writes inside pass. Else `mv .git/worktrees/peer x` takes the peer's
    // protected files along to a writable name.
    for dir in policy.pins() {
        let _ = writeln!(
            out,
            "(deny file-write* (literal {}))",
            quote(&dir.display().to_string())
        );
    }

    for dir in passages(&rules) {
        let _ = writeln!(
            out,
            "(allow file-read-metadata (literal {}))",
            quote(&dir.display().to_string())
        );
    }

    // other apps run outside the sandbox: 0 Apple Event (`osascript … do script`), 0 Launch
    // Services open (`open x.command`)
    out.push_str("(deny appleevent-send)\n(deny lsopen)\n");

    // macOS refuses a setuid exec inside Seatbelt (`operation not permitted: /bin/ps`): the
    // system tool runs outside the sandbox. It reads the process list, writes nothing; a
    // setuid exec drops DYLD_* env. A copy without the setuid bit runs, but reads 0 CPU time
    // of any process (`ps -o time=`: 0:00.00)
    for tool in SETUID_TOOLS {
        let _ = writeln!(out, "(allow process-exec (with no-sandbox) (literal {}))", quote(tool));
    }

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

/// The dirs between a hidden dir and a rule's path inside it (the hidden dir too): a stat of
/// them passes, their contents stay hidden. git resolves a worktree's real path dir by dir: a
/// worktree inside the hidden worktrees dir fails else ("Invalid path"). bwrap: a tmpfs there.
fn passages(rules: &[(Rule, PathBuf)]) -> BTreeSet<PathBuf> {
    let hidden: Vec<&PathBuf> = rules
        .iter()
        .filter(|(rule, _)| *rule == Rule::Hide)
        .map(|(_, path)| path)
        .collect();

    rules
        .iter()
        .filter(|(rule, _)| *rule != Rule::Hide)
        .flat_map(|(_, path)| {
            let outer = hidden.iter().find(|dir| path.starts_with(dir) && path != **dir);

            outer.map_or_default(|outer| {
                path.ancestors()
                    .skip(1)
                    .take_while(|dir| dir.starts_with(outer))
                    .map(PathBuf::from)
                    .collect::<Vec<_>>()
            })
        })
        .collect()
}

/// The profile line of RULE on the paths FILTER (`subpath "/x"`, `regex #"^/x"`) names.
fn line(rule: Rule, filter: &str) -> String {
    match rule {
        Rule::Hide => format!("(deny file-read* file-write* ({filter}))"),
        Rule::Write | Rule::Layered => format!("(allow file-read* file-write* ({filter}))"),
        Rule::Read => format!("(allow file-read* ({filter}))\n(deny file-write* ({filter}))"),
        Rule::Protect => format!("(deny file-write* ({filter}))"),
    }
}

/// TEXT as a profile string literal.
fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}
