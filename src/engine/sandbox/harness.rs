//! The harnesses' own sandboxes inside codehead's: Codex's sandbox mode, Claude Code's `--settings` sandbox.

use std::path::PathBuf;

use crate::infra::sandbox::{Backend, Endpoint, Network, Policy};

/// Off only by `sandbox = "off"`, by `>sandbox`, or in Seatbelt: macOS refuses a sandbox inside a sandbox.
pub(crate) fn codex_sandbox(
    agent: &crate::engine::roster::Agent,
    thread: Option<&crate::engine::store::Thread>,
    confined: bool,
) -> &'static str {
    let nested_refused = confined && matches!(crate::infra::sandbox::backend(), Ok(Backend::Seatbelt(_)));
    let off = crate::infra::config::sandbox().tier == "off" || agent.sandbox_off(thread);

    if agent.mode == "plan" {
        "read-only"
    } else if off || nested_refused {
        "danger-full-access"
    } else {
        "workspace-write"
    }
}

/// Writable: POLICY's write paths when confined, else EXTRA. Network on: codehead's sandbox sets the network.
pub(crate) fn codex_workspace(policy: Option<&Policy>, extra: &[PathBuf]) -> serde_json::Value {
    let roots: Vec<String> = policy
        .map_or(extra, |policy| policy.write.as_slice())
        .iter()
        .filter(|path| path.exists())
        .map(|path| path.display().to_string())
        .collect();

    serde_json::json!({"writable_roots": roots, "network_access": true})
}

/// On where it can start: Linux needs bwrap + socat, macOS refuses a sandbox inside Seatbelt.
pub(crate) fn claude_sandbox(policy: &Policy) -> Option<serde_json::Value> {
    let bwrap = matches!(crate::infra::sandbox::backend(), Ok(Backend::Bwrap(_)));
    if !bwrap || crate::infra::paths::which("socat").is_none() {
        return None;
    }

    let port = crate::infra::sandbox::tools_port(policy).or_else(super::network::open_proxy_port)?;

    Some(claude_settings(policy, port))
}

/// Claude Code's `--settings` of its own sandbox in POLICY, its traffic to the proxy at PORT.
pub(crate) fn claude_settings(policy: &Policy, port: u16) -> serde_json::Value {
    let paths = |list: &[PathBuf]| -> Vec<String> {
        list.iter()
            .filter(|path| path.exists())
            .map(|path| path.display().to_string())
            .collect()
    };

    // hide the harness's own proxy socket from its Bash too: it allows every Unix socket, for the shims
    let mut hidden = policy.hide.clone();

    if let (Some(_), Network::Proxy(Endpoint::Unix(socket))) = (&policy.tools, &policy.network) {
        hidden.push(socket.clone());
    }

    serde_json::json!({"sandbox": {
        "enabled": true,
        "failIfUnavailable": true,
        "autoAllowBashIfSandboxed": true,
        "filesystem": {
            "allowWrite": paths(&policy.write),
            "denyRead": paths(&hidden),
            "denyWrite": paths(&[policy.protect.as_slice(), policy.read.as_slice()].concat()),
            "allowRead": paths(&policy.read),
        },
        "network": {"httpProxyPort": port, "allowAllUnixSockets": true},
    }})
}

#[cfg(test)]
#[path = "sandbox_harness_tests.rs"]
mod tests;
