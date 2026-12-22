//! How each harness gives its model list: Claude Code and Codex answer over their own protocol, others over ACP.

use std::process::Command;
use std::time::Duration;

use serde_json::{Value, json};

use super::models::{Model, TIMEOUT, Talk, acp, probe};
use crate::engine::accounts::harness_of_key;
use crate::engine::harnesses::{self, Drive};

/// The models of LOGIN, read now (slow: a CLI or a probe).
pub(crate) fn read(login: &str) -> Result<Vec<Model>, String> {
    let name = harness_of_key(login);
    let account = login.split_once('@').map(|(_, account)| account);
    let harness = harnesses::get(name).ok_or_else(|| format!("unknown harness {name}"))?;

    let probe = || {
        harnesses::acp_command(harness, None)
            .ok_or_else(|| "0 ACP command".to_string())
            .and_then(|command| acp(&command, TIMEOUT))
    };

    let models = match (harness.name, &harness.drive) {
        ("claude", _) | (_, Drive::Claude) => claude_models(account),
        ("codex", _) => codex_models(account).or_else(|error| codex_cached(account).ok_or(error)),
        ("opencode", _) => {
            let own = match run(&["opencode".into(), "models".into()], TIMEOUT).map(|text| lines(&text)) {
                Ok(models) if !models.is_empty() => Ok(models),
                _ => probe(),
            };

            with_endpoints(own)
        }
        _ => probe(),
    }?;
    if models.is_empty() {
        return Err(format!("{name} lists 0 models"));
    }

    Ok(models)
}

/// Claude Code's answer to `initialize`: 0 prompt, 0 tokens. The owner's settings count (they can remap an alias).
fn claude_models(account: Option<&str>) -> Result<Vec<Model>, String> {
    let mut command = Command::new("claude");

    command.args(["-p", "--verbose", "--input-format", "stream-json", "--output-format"]);
    command.args(["stream-json", "--settings", r#"{"disableAllHooks":true}"#]);
    command.args(["--strict-mcp-config", "--tools", "", "--no-session-persistence"]);
    crate::engine::accounts::apply(&mut command, "claude", account, false)?;

    let mut talk = Talk::start(command, TIMEOUT)?;

    talk.send(&json!({"type": "control_request", "request_id": "models", "request": {"subtype": "initialize"}}))?;

    let answer = talk.until(|message| (message["type"] == "control_response").then(|| message["response"].clone()))?;
    if let Some(error) = answer["error"].as_str() {
        return Err(error.to_string());
    }

    Ok(claude_list(&answer["response"]))
}

/// The models of an `initialize` RESPONSE.
fn claude_list(response: &Value) -> Vec<Model> {
    let text = |model: &Value, field: &str| model[field].as_str().map(String::from);

    response["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|model| {
            Some(Model {
                id: text(model, "value")?,
                name: text(model, "displayName").unwrap_or_default(),
                exact: text(model, "resolvedModel"),
                upgrade: None,
            })
        })
        .collect()
}

/// Codex's `model/list`, every page.
fn codex_models(account: Option<&str>) -> Result<Vec<Model>, String> {
    let mut command = Command::new("codex");

    command
        .args(crate::engine::accounts::codex_args(account))
        .arg("app-server");
    crate::engine::accounts::apply(&mut command, "codex", account, false)?;

    codex_talk(command)
}

fn codex_talk(command: Command) -> Result<Vec<Model>, String> {
    let mut talk = Talk::start(command, TIMEOUT)?;
    let init =
        json!({"clientInfo": {"name": "codehead", "title": "codehead", "version": crate::infra::update::VERSION}});

    talk.call("initialize", &init)?;
    talk.send(&json!({"method": "initialized"}))?;

    let mut models = Vec::new();
    let mut cursor = Value::Null;

    loop {
        let page = talk.call("model/list", &json!({"cursor": cursor}))?;

        models.extend(codex_page(&page));
        cursor = page["nextCursor"].clone();

        if !cursor.is_string() {
            return Ok(models);
        }
    }
}

/// The models of 1 `model/list` PAGE that codex's own picker shows.
fn codex_page(page: &Value) -> Vec<Model> {
    page["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|model| model["hidden"].as_bool() != Some(true))
        .filter_map(|model| {
            Some(Model {
                id: model["model"].as_str().or_else(|| model["id"].as_str())?.into(),
                name: model["displayName"].as_str().unwrap_or_default().into(),
                exact: None,
                upgrade: model["upgrade"].as_str().map(String::from),
            })
        })
        .collect()
}

/// The list codex keeps in ACCOUNT's home. 0 ACCOUNT: `~/.codex`, else an account's (0 login of its own).
fn codex_cached(account: Option<&str>) -> Option<Vec<Model>> {
    let home_of = |name: &str| crate::engine::accounts::dir("codex", name);

    let homes = match account {
        Some(name) => vec![home_of(name)],
        None => std::iter::once(crate::infra::config::home().join(".codex"))
            .chain(crate::engine::accounts::names("codex").iter().map(|name| home_of(name)))
            .collect(),
    };

    homes
        .iter()
        .map(|home| std::fs::read_to_string(home.join("models_cache.json")).map_or_default(|text| codex_cache(&text)))
        .find(|models| !models.is_empty())
}

/// OWN and the models of every endpoint that answers, as `<endpoint>/<model>`: a provider codehead gives `OpenCode`.
fn with_endpoints(own: Result<Vec<Model>, String>) -> Result<Vec<Model>, String> {
    let served: Vec<Model> = crate::engine::endpoints::all()
        .iter()
        .flat_map(|endpoint| {
            crate::engine::endpoints::models(endpoint)
                .unwrap_or_default()
                .into_iter()
                .map(|id| Model {
                    id: format!("{}/{id}", endpoint.name),
                    name: format!("{} · {}", endpoint.name, endpoint.url),
                    ..Default::default()
                })
        })
        .collect();

    match own {
        Ok(mut models) => {
            models.splice(0..0, served);
            Ok(models)
        }
        Err(_) if !served.is_empty() => Ok(served),
        Err(error) => Err(error),
    }
}

/// `~/.codex/models_cache.json`: the models the codex picker lists (`visibility: list`), by priority.
pub(crate) fn codex_cache(text: &str) -> Vec<Model> {
    let root: Value = serde_json::from_str(text).unwrap_or_default();

    let mut ranked: Vec<(i64, Model)> = root["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|model| {
            model["visibility"]
                .as_str()
                .is_none_or(|visibility| visibility == "list")
                && model["supported_in_api"].as_bool() != Some(false)
        })
        .filter_map(|model| {
            let id = model["slug"].as_str()?.to_string();

            Some((
                model["priority"].as_i64().unwrap_or(i64::MAX),
                Model {
                    id,
                    name: model["display_name"].as_str().unwrap_or_default().to_string(),
                    ..Default::default()
                },
            ))
        })
        .collect();

    ranked.sort_by_key(|(priority, _)| *priority);
    ranked.into_iter().map(|(_, model)| model).collect()
}

/// 1 model id per line (`opencode models`).
pub(crate) fn lines(text: &str) -> Vec<Model> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.contains(' '))
        .map(|line| Model {
            id: line.into(),
            ..Default::default()
        })
        .collect()
}

/// Stdout of CMD (max. TIMEOUT), as a probe; the process goes in every case.
pub(super) fn run(cmd: &[String], timeout: Duration) -> Result<String, String> {
    let (bin, args) = cmd.split_first().ok_or("empty command")?;
    let mut command = Command::new(bin);

    command.args(args);

    // a failed run's text never becomes model ids (cached for a day)
    probe(command, None, timeout)?.text(bin, timeout)
}

#[cfg(test)]
#[path = "model_reads_tests.rs"]
mod tests;
