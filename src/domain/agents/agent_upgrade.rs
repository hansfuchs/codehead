//! Newer versions of an agent's model: found by the ids alone, so a model of tomorrow needs 0 new codehead.

use super::model_name;
use crate::engine::roster;
use crate::infra::models::Model;

/// An id's words (sorted) and its version: `claude-3-5-sonnet-20241022` → `[claude, sonnet]`, `[3, 5]`.
fn parts(id: &str) -> (Vec<String>, Vec<u32>) {
    let lowered = id.to_lowercase();
    let mut words = Vec::new();
    let mut version = Vec::new();

    for token in lowered.split(|character: char| !character.is_alphanumeric()) {
        let digits = token.chars().all(|character| character.is_ascii_digit());
        let date = digits && token.len() == 8;
        let numbered = digits && token.len() <= 2 && (token == "0" || !token.starts_with('0'));

        match token.parse() {
            _ if token.is_empty() || date => {}
            Ok(number) if numbered => version.push(number),
            _ => words.push(token.to_string()),
        }
    }

    while version.last() == Some(&0) {
        version.pop();
    }

    words.sort();

    (words, version)
}

/// The newer version of MODEL in LISTED: its provider's own successor, else the same words with the highest version.
/// None for an alias: it moves by itself.
pub(crate) fn upgrade_of(model: &str, listed: &[Model]) -> Option<String> {
    let named = listed
        .iter()
        .find(|entry| entry.id == model)
        .and_then(|entry| entry.upgrade.clone())
        .filter(|named| listed.iter().any(|entry| entry.id == *named));
    if named.is_some() {
        return named;
    }

    let (words, version) = parts(model);
    if version.is_empty() {
        return None;
    }

    listed
        .iter()
        .map(|entry| entry.exact.as_ref().unwrap_or(&entry.id))
        .map(|id| (parts(id), id))
        .filter(|((other, newer), _)| *other == words && *newer > version)
        .max_by(|((_, left), _), ((_, right), _)| left.cmp(right))
        .map(|(_, id)| id.clone())
}

/// What an upgrade FROM → TO changes: `5.6`, or the whole name when more than the version does.
pub(crate) fn upgrade_label(from: &str, to: &str) -> String {
    let ((from_words, _), (to_words, version)) = (parts(from), parts(to));
    if from_words != to_words {
        return model_name(to);
    }

    version.iter().map(u32::to_string).collect::<Vec<_>>().join(".")
}

/// AFTER is news to who had BEFORE (ids or drawn names): another model, or a higher version of it.
pub(crate) fn is_newer(before: &str, after: &str) -> bool {
    let ((words, version), (new_words, new_version)) = (parts(before), parts(after));

    words != new_words || new_version > version
}

/// Agent NAME from model FROM to TO, the rest of its file as it is. A model changed meanwhile stays.
pub(crate) fn set_model(name: &str, from: &str, to: &str) -> Result<(), String> {
    let mut record = roster::get(name).ok_or_else(|| format!("no agent {name}"))?;
    if record.model.as_deref() != Some(from) {
        return Err(format!("{name}: its model changed meanwhile · r: reload"));
    }

    record.model = Some(to.to_string());
    roster::save(&record)
}

/// Agent NAME gets 0 offer of model TO (None: of every version again).
pub(crate) fn set_skip(name: &str, to: Option<String>) -> Result<(), String> {
    let mut record = roster::get(name).ok_or_else(|| format!("no agent {name}"))?;

    record.skip_model = to;
    roster::save(&record)
}

#[cfg(test)]
#[path = "agent_upgrade_tests.rs"]
mod tests;
