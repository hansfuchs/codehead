//! What the agents and the reviewer model read of the ledger: the lead's 1 ask to confirm the
//! checks, red checks once per tree, the reviewer's evidence section. All ride along with a
//! message already on its way: 0 extra turns.

use std::fmt::Write as _;
use std::path::Path;

use serde_json::Value;

use super::{Config, Kind, discover, ledger, pick};

/// The lead's 1 ask (0 `checks.toml`, never asked on thread ID): the candidates of DIR.
pub(crate) fn nudge(id: &str, dir: &Path) -> Option<String> {
    if super::config::path(dir).is_file() || ledger::load(id).is_some_and(|ledger| ledger.asked) {
        return None;
    }

    ledger::update(id, |ledger| ledger.asked = true);

    let candidates = discover(dir);
    let mut text = String::from(
        "[codehead checks] This repo has 0 `.codehead/checks.toml`: codehead runs the confirmed checks after every turn that changes files and blocks ship on a red one. Confirm once with the `thread` tool, op `checks`, `checks` = {\"test\": …, \"lint\": …, \"types\": …, \"format\": …} (\"\" = this repo has 0 such check; read-only commands, never one that writes files). Candidates found:\n",
    );

    if candidates.is_empty() {
        text.push_str("- 0 found: read the repo's docs and CI for its commands.\n");
    }

    for candidate in &candidates {
        let _ = writeln!(
            text,
            "- {}: `{}` ({})",
            candidate.kind.key(),
            candidate.command,
            candidate.source
        );
    }

    Some(text)
}

/// The `thread` op `checks` of an agent in DIR: ARGS `checks` writes `checks.toml`; 0 `checks`:
/// the candidates and the file now.
pub(crate) fn confirm(dir: &Path, args: &Value) -> Result<String, String> {
    let Some(given) = args["checks"].as_object() else {
        let now = super::config::load(dir).map(|loaded| loaded.map(|config| config.commands()));
        let proposal = pick(&discover(dir));

        return Ok(format!(
            "checks.toml now: {now:?}\nproposal from discovery: {:?}",
            proposal.commands()
        ));
    };

    let mut config = match super::config::load(dir) {
        Some(Ok(config)) => config,
        _ => Config::default(),
    };

    for kind in Kind::COMMANDS {
        if let Some(command) = given.get(kind.key()).and_then(Value::as_str) {
            config.set(kind, command);
        }
    }

    super::config::save(dir, &config)?;

    Ok(format!(
        "{} written: {}. codehead runs them after your next turn that changes files.",
        super::config::path(dir).display(),
        config
            .commands()
            .iter()
            .map(|(kind, command)| format!("{} `{command}`", kind.key()))
            .collect::<Vec<_>>()
            .join(", ")
    ))
}

/// Red checks of thread ID's ledger the agents have not read yet: their digests, once per tree.
pub(crate) fn red_note(id: &str) -> Option<String> {
    let current = ledger::load(id)?;

    if current.red().is_empty() || current.told == current.tree || current.tree.is_empty() {
        return None;
    }

    ledger::update(id, |ledger| ledger.told = ledger.tree.clone());

    let mut text = String::from("[codehead checks] Red after the last turn (codehead ran these, fix the cause):\n");

    for run in current.red() {
        let _ = writeln!(text, "- {} `{}`", run.badge(), run.command);

        for marker in run.markers.iter().take(10) {
            let _ = writeln!(text, "  {}:{} {}", marker.path, marker.line, marker.text);
        }

        if !run.digest.is_empty() {
            let digest: String = run.digest.chars().take(1500).collect();
            let _ = writeln!(text, "```text\n{digest}\n```");
        }
    }

    Some(text)
}

/// The reviewer model's evidence: what the checks found, so it judges what they cannot.
pub(crate) fn review_section(id: &str) -> String {
    let Some(current) = ledger::load(id).filter(|ledger| !ledger.runs.is_empty()) else {
        return String::new();
    };

    let mut text = format!(
        "Evidence ledger (codehead ran these on this diff; do not report what they already report, judge what they cannot: logic, design, missing cases):\n{}\n",
        current.row()
    );

    for run in current.red() {
        for marker in run.markers.iter().take(20) {
            let _ = writeln!(text, "- {}:{} {}", marker.path, marker.line, marker.text);
        }
    }

    if !current.untested.is_empty() {
        let _ = writeln!(
            text,
            "Source changed without a test change: {}. Say whether the change needs a test.",
            current.untested.join(", ")
        );
    }

    text.push('\n');

    text
}

#[cfg(test)]
#[path = "checks_notes_tests.rs"]
mod tests;
