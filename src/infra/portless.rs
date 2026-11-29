//! portless (vercel-labs/portless): dev servers at stable `https://<name>.localhost` URLs, 1 per
//! worktree (the branch's last segment as a subdomain). Setting `ports`: `auto` (default:
//! portless when it is on PATH), `portless`, `block` (only the $`CODEHEAD_PORT` block). The port
//! block stays for databases and other non-HTTP services.

use std::process::{Command, Stdio};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    #[default]
    Auto,
    Portless,
    Block,
}

impl Mode {
    pub(crate) fn parse(text: &str) -> Option<Mode> {
        match text.trim() {
            "auto" => Some(Mode::Auto),
            "portless" => Some(Mode::Portless),
            "block" => Some(Mode::Block),
            _ => None,
        }
    }
}

/// Agents start dev servers through portless (setting `ports`, portless on PATH).
pub(crate) fn active() -> bool {
    crate::infra::config::ports() != Mode::Block && crate::infra::paths::on_path("portless")
}

/// The worktree label of BRANCH as portless makes it: its last segment, lower case, letters,
/// digits and `-` (others: `-`), trimmed of `-`.
pub(crate) fn prefix(branch: &str) -> String {
    let last = branch.rsplit('/').next().unwrap_or(branch).to_lowercase();

    let label: String = last
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '-'
            }
        })
        .collect();

    label.trim_matches('-').chars().take(63).collect()
}

/// URLs of the live routes (`portless list --json`): (hostname, url).
pub(crate) fn routes() -> Vec<(String, String)> {
    let Ok(out) = Command::new("portless")
        .args(["list", "--json"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return Vec::new();
    };

    parse_routes(&String::from_utf8_lossy(&out.stdout))
}

fn parse_routes(json: &str) -> Vec<(String, String)> {
    let root: serde_json::Value = serde_json::from_str(json.trim()).unwrap_or_default();

    root["routes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|route| {
            Some((
                route["hostname"].as_str()?.to_string(),
                route["url"].as_str()?.to_string(),
            ))
        })
        .collect()
}

/// The URLs of ROUTES that belong to worktree label PREFIX (`<prefix>.<app>.localhost`).
pub(crate) fn urls_of(routes: &[(String, String)], prefix: &str) -> Vec<String> {
    if prefix.is_empty() {
        return Vec::new();
    }

    routes
        .iter()
        .filter(|(hostname, _)| hostname.starts_with(&format!("{prefix}.")))
        .map(|(_, url)| url.clone())
        .collect()
}

/// portless's local CA is in the OS trust store (`portless doctor`). None: 0 portless, or a
/// doctor that says nothing of it. codehead only reads this: `portless trust` runs after the
/// owner's own yes, never by itself.
pub(crate) fn ca_trusted() -> Option<bool> {
    if !crate::infra::paths::on_path("portless") {
        return None;
    }

    let out = Command::new("portless")
        .args(["doctor", "--json"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;

    parse_ca_trusted(&String::from_utf8_lossy(&out.stdout))
}

fn parse_ca_trusted(json: &str) -> Option<bool> {
    let root: serde_json::Value = serde_json::from_str(json.trim()).ok()?;

    let finding = root["findings"].as_array()?.iter().find(|finding| {
        finding["message"]
            .as_str()
            .is_some_and(|message| message.contains("Local CA"))
    })?;

    Some(finding["status"] == "ok")
}

/// The system prompt lines on dev servers: the same for every branch ($`PORTLESS_PREFIX`), so a
/// renamed branch keeps the prompt (and the harness's prompt cache).
pub(crate) fn prompt() -> String {
    "\nDev servers: start them through portless (`portless run <command>`, e.g. `portless run pnpm dev`): it picks a free port (PORT) and serves the app at $PORTLESS_PREFIX.<app>.localhost (`portless get <app>` prints the full URL). Never pick HTTP ports by hand; give the owner the URL. Use $CODEHEAD_PORT only for non-HTTP services (databases, queues).".into()
}

#[cfg(test)]
#[path = "portless_tests.rs"]
mod tests;
