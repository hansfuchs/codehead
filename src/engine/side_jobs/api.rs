//! A side job on an OpenAI-compatible server (`POST <endpoint>/chat/completions`): Ollama,
//! LM Studio, vLLM, llama.cpp, any hosted one. Over `curl` (as the rest of codehead's HTTP).
//! The key: `$CODEHEAD_API_KEY_<NAME>`, else `$CODEHEAD_API_KEY` (unset: 0 key, as local servers
//! want), in a 0600 file for curl, never on the command line.

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::process::Command;

use serde_json::{Value, json};

use super::Ask;

/// Most seconds a side job gets (a local model on a CPU is slow).
const MAX_SECONDS: &str = "600";

pub(super) fn ask(endpoint: &str, model: &str, ask: &Ask) -> Result<String, String> {
    let body = body(model, ask).to_string();
    let header = key_file(endpoint)?;
    let mut command = Command::new("curl");

    command
        .args(["--silent", "--show-error", "--max-time", MAX_SECONDS])
        .args(["-H", "Content-Type: application/json"])
        .args(["--data-binary", "@-"])
        .arg(format!("{}/chat/completions", endpoint.trim_end_matches('/')));

    if let Some(file) = &header {
        command.arg("-H").arg(format!("@{}", file.display()));
    }

    let result = post(command, &body);

    if let Some(file) = header {
        let _ = std::fs::remove_file(file);
    }

    content(&result?)
}

/// The request: system + user message; with a schema also `response_format` (servers without
/// it still get the rule in the prompt).
pub(super) fn body(model: &str, ask: &Ask) -> Value {
    let mut body = json!({
        "model": model,
        "stream": false,
        "messages": [
            {"role": "system", "content": ask.system},
            {"role": "user", "content": super::with_schema(ask.prompt, ask.schema)},
        ],
    });

    if let Some(schema) = ask.schema {
        body["response_format"] = json!({"type": "json_schema", "json_schema": {"name": "result", "schema": schema}});
    }

    body
}

fn post(command: Command, body: &str) -> Result<String, String> {
    crate::infra::process::run(command, Some(body.as_bytes()), super::TIMEOUT)
        .map_err(|error| format!("curl: {error}"))?
        .text("curl", super::TIMEOUT)
}

/// The answer text in response OUT, or the server's error.
pub(super) fn content(out: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(out).map_err(|_| {
        let first = out.lines().next().unwrap_or_default();

        format!("not a chat completion: {}", first.chars().take(120).collect::<String>())
    })?;

    if let Some(error) = value.get("error") {
        let message = error["message"].as_str().or_else(|| error.as_str()).unwrap_or("error");

        return Err(message.to_string());
    }

    value["choices"][0]["message"]["content"]
        .as_str()
        .map(String::from)
        .ok_or_else(|| "0 choices in the answer".into())
}

/// The key of ENDPOINT (`engine::endpoints::key`) as a curl header file (0600). None: 0 key.
fn key_file(endpoint: &str) -> Result<Option<std::path::PathBuf>, String> {
    let Some(key) = crate::engine::endpoints::key(endpoint) else {
        return Ok(None);
    };

    // the keys dir: hidden in every sandbox (the shared temp dir: an agent there reads it)
    let file = crate::engine::auth::ensure_keys_dir()
        .map_err(|error| format!("key file: {error}"))?
        .join(format!("api-{}", crate::engine::new_id()));

    // host file: codehead's own keys dir, create_new
    let mut handle = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&file)
        .map_err(|error| format!("key file: {error}"))?;

    writeln!(handle, "Authorization: Bearer {}", key.trim()).map_err(|error| format!("key file: {error}"))?;

    Ok(Some(file))
}
