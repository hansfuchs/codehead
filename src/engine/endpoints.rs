//! Local and hosted model servers that speak the `OpenAI` API (`<url>/chat/completions`,
//! `<url>/models`): Ollama, LM Studio, vLLM, llama.cpp's `llama-server`, any hosted one. Presets
//! by name, plus the `endpoints` setting (`gpu=http://gpu.lan:8000/v1, …`, a name there replaces
//! a preset). Side jobs call them directly (`api:<name>:<model>`); an `OpenCode` agent with the
//! model `<name>/<model>` gets them as a provider: codehead writes the provider config
//! (`<data dir>/opencode/<endpoint>-<model>.json`) and points `OPENCODE_CONFIG` at it.

use std::process::{Command, Stdio};

use serde_json::{Value, json};

/// OpenAI-compatible servers by name, on their default ports.
pub(crate) const PRESETS: [(&str, &str); 4] = [
    ("ollama", "http://localhost:11434/v1"),
    ("lmstudio", "http://localhost:1234/v1"),
    ("vllm", "http://localhost:8000/v1"),
    ("llamacpp", "http://127.0.0.1:8080/v1"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Endpoint {
    pub name: String,
    /// The base URL, `…/v1`.
    pub url: String,
}

/// The `endpoints` setting TEXT: `name=url` pairs, comma-separated. Err(why) for a bad pair.
pub(crate) fn parse(text: &str) -> Result<Vec<Endpoint>, String> {
    text.split(',')
        .map(str::trim)
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (name, url) = pair.split_once('=').ok_or_else(|| format!("{pair}: name=url"))?;
            let (name, url) = (name.trim(), url.trim().trim_end_matches('/'));

            if !crate::engine::roster::valid_name(name) {
                return Err(format!("{name}: a name of letters, digits, - or _"));
            }

            if !(url.starts_with("http://") || url.starts_with("https://")) {
                return Err(format!("{url}: http:// or https:// URL"));
            }

            Ok(Endpoint {
                name: name.to_string(),
                url: url.to_string(),
            })
        })
        .collect()
}

/// The presets, then the `endpoints` setting (a name there replaces the preset).
pub(crate) fn all() -> Vec<Endpoint> {
    let own = crate::infra::config::endpoints()
        .and_then(|text| parse(&text).ok())
        .unwrap_or_default();

    let mut out: Vec<Endpoint> = PRESETS
        .iter()
        .filter(|(name, _)| !own.iter().any(|endpoint| endpoint.name == *name))
        .map(|(name, url)| Endpoint {
            name: (*name).to_string(),
            url: (*url).to_string(),
        })
        .collect();

    out.extend(own);
    out
}

/// Endpoint NAME.
pub(crate) fn get(name: &str) -> Option<Endpoint> {
    all().into_iter().find(|endpoint| endpoint.name == name)
}

/// The key of the endpoint at URL: `$CODEHEAD_API_KEY_<NAME>`, else `$CODEHEAD_API_KEY`. None:
/// 0 key (local servers want none).
pub(crate) fn key(url: &str) -> Option<String> {
    let named = all()
        .into_iter()
        .find(|endpoint| endpoint.url == url.trim_end_matches('/'))
        .and_then(|endpoint| {
            let var = format!("CODEHEAD_API_KEY_{}", endpoint.name.to_uppercase().replace('-', "_"));

            std::env::var(var).ok()
        });

    named
        .or_else(|| std::env::var("CODEHEAD_API_KEY").ok())
        .filter(|key| !key.trim().is_empty())
}

/// The model ids ENDPOINT serves (`GET <url>/models`, max. 2 s). Keys are not sent: a hosted
/// server that wants one answers with an error, local ones list their models.
pub(crate) fn models(endpoint: &Endpoint) -> Result<Vec<String>, String> {
    let out = Command::new("curl")
        .args(["--silent", "--show-error", "--fail", "--max-time", "2"])
        .arg(format!("{}/models", endpoint.url))
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("curl: {error}"))?;

    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr)
            .lines()
            .next()
            .unwrap_or("0 answer")
            .to_string());
    }

    let value: Value = serde_json::from_slice(&out.stdout).map_err(|error| format!("{}: {error}", endpoint.name))?;

    Ok(model_ids(&value))
}

/// The ids of a `/models` answer VALUE (`data[].id`; Ollama's native `models[].name` too).
pub(crate) fn model_ids(value: &Value) -> Vec<String> {
    let data = value["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|model| model["id"].as_str());
    let native = value["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|model| model["name"].as_str());

    let mut ids: Vec<String> = data.chain(native).map(String::from).collect();

    ids.dedup();
    ids
}

/// The endpoint and model of an agent's model MODEL (`llamacpp/local-model`): None when its
/// prefix names 0 endpoint (`anthropic/…`, `opencode/…`: the harness's own providers).
pub(crate) fn of_model(model: &str) -> Option<(Endpoint, String)> {
    let (name, rest) = model.split_once('/')?;

    get(name)
        .filter(|_| !rest.is_empty())
        .map(|endpoint| (endpoint, rest.to_string()))
}

/// The `OpenCode` config with ENDPOINT as provider (its name) serving MODEL, in the format of
/// `OpenCode` MAJOR (2: `providers` + `package` + `settings`; 1: `provider` + `npm` + `options`).
/// The context window ENDPOINT serves (llama.cpp's `GET <base>/props`: `n_ctx`, max. 1 s).
/// None: unknown (other servers).
pub(crate) fn context_of(endpoint: &Endpoint) -> Option<u64> {
    let base = endpoint.url.trim_end_matches("/v1");
    let out = Command::new("curl")
        .args(["--silent", "--fail", "--max-time", "1"])
        .arg(format!("{base}/props"))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let value: Value = serde_json::from_slice(&out.stdout).ok()?;

    value["default_generation_settings"]["n_ctx"]
        .as_u64()
        .filter(|size| *size > 0)
}

/// The `limit` of a model with a context window of SIZE: output 1/8 of it, max. 8192 (`OpenCode`
/// keeps that much free before it compacts).
pub(crate) fn limit(size: u64) -> Value {
    json!({"context": size, "output": (size / 8).min(8192)})
}

pub(crate) fn opencode_config(endpoint: &Endpoint, model: &str, major: u32) -> Value {
    let key = key(&endpoint.url).map_or_else(
        || "not-required".to_string(),
        |_| format!("{{env:{}}}", key_var(endpoint)),
    );
    let entry = json!({"name": format!("{model} ({})", endpoint.name), "capabilities": {"tools": true, "input": ["text"], "output": ["text"]}});
    let name = format!("{} (codehead)", endpoint.name);

    if major >= 2 {
        return json!({"$schema": "https://opencode.ai/config.json", "providers": {endpoint.name.clone(): {
            "name": name, "package": "aisdk:@ai-sdk/openai-compatible",
            "settings": {"baseURL": endpoint.url, "apiKey": key}, "models": {model: entry}}}});
    }

    json!({"$schema": "https://opencode.ai/config.json", "provider": {endpoint.name.clone(): {
        "name": name, "npm": "@ai-sdk/openai-compatible",
        "options": {"baseURL": endpoint.url, "apiKey": key}, "models": {model: {"name": entry["name"]}}}}})
}

/// The env var `OpenCode` reads ENDPOINT's key from.
fn key_var(endpoint: &Endpoint) -> String {
    let named = format!("CODEHEAD_API_KEY_{}", endpoint.name.to_uppercase().replace('-', "_"));

    if std::env::var(&named).is_ok() {
        named
    } else {
        "CODEHEAD_API_KEY".into()
    }
}

/// The major version of the `OpenCode` CLI (`opencode --version`: `opencode v2.0.18`), once per
/// process. 0 answer: 2 (the current format).
fn opencode_major() -> u32 {
    static MAJOR: std::sync::OnceLock<u32> = std::sync::OnceLock::new();

    *MAJOR.get_or_init(|| {
        let mut command = Command::new("opencode");

        command.arg("--version");

        // a first-run prompt or an update check never holds every caller
        let out = crate::infra::models::probe(command, None, std::time::Duration::from_secs(10))
            .ok()
            .filter(crate::infra::process::Finished::success);

        out.and_then(|out| {
            let text = String::from_utf8_lossy(&out.stdout).into_owned();
            let digits = text
                .split(|character: char| !character.is_ascii_digit())
                .find(|part| !part.is_empty())?;

            digits.parse().ok()
        })
        .unwrap_or(2)
    })
}

/// The `OPENCODE_CONFIG` FILE for an `OpenCode` session on MODEL: written when MODEL's prefix
/// names an endpoint, with SERVERS (ACP `mcpServers` entries) as its MCP servers. None: 0
/// endpoint, or the owner set `OPENCODE_CONFIG` (theirs wins).
pub(crate) fn opencode_env(
    model: Option<&str>,
    servers: &[Value],
    file: &std::path::Path,
) -> Option<std::path::PathBuf> {
    if std::env::var_os("OPENCODE_CONFIG").is_some() {
        return None;
    }

    let (endpoint, id) = of_model(model?)?;
    let major = opencode_major();
    let mut config = opencode_config(&endpoint, &id, major);
    let providers = if major >= 2 { "providers" } else { "provider" };

    if let Some(size) = context_of(&endpoint) {
        config[providers][&endpoint.name]["models"][&id]["limit"] = limit(size);
    }

    if !servers.is_empty() {
        let entries = opencode_mcp(servers);

        if major >= 2 {
            config["mcp"] = json!({"servers": entries});
        } else {
            config["mcp"] = entries;
        }
    }

    super::write_atomic(file, config.to_string().as_bytes()).ok()?;

    Some(file.to_path_buf())
}

/// ACP `mcpServers` entries as `OpenCode` MCP servers, by name: `codemode: false` (the tools go
/// to the model as tools, not behind `execute`).
pub(crate) fn opencode_mcp(servers: &[Value]) -> Value {
    let pairs = |list: &Value| -> serde_json::Map<String, Value> {
        list.as_array()
            .into_iter()
            .flatten()
            .filter_map(|pair| Some((pair["name"].as_str()?.to_string(), pair["value"].clone())))
            .collect()
    };

    let entries: serde_json::Map<String, Value> = servers
        .iter()
        .filter_map(|server| {
            let name = server["name"].as_str()?.to_string();

            let entry = if server["type"] == "http" || server["type"] == "sse" {
                json!({"type": "remote", "url": server["url"], "headers": pairs(&server["headers"]), "codemode": false})
            } else {
                let mut command = vec![server["command"].clone()];

                command.extend(server["args"].as_array().cloned().unwrap_or_default());
                json!({"type": "local", "command": command, "environment": pairs(&server["env"]), "codemode": false})
            };

            Some((name, entry))
        })
        .collect();

    Value::Object(entries)
}

#[cfg(test)]
#[path = "endpoints_tests.rs"]
mod tests;
