//! A side job on an OpenAI-compatible server (`POST <endpoint>/chat/completions`): Ollama,
//! LM Studio, vLLM, llama.cpp, any hosted one. Over `curl` (as the rest of codehead's HTTP).
//! The key: `$CODEHEAD_API_KEY_<NAME>`, else `$CODEHEAD_API_KEY` (unset: 0 key, as local servers
//! want), in a 0600 file for curl, never on the command line.

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::process::{Command, Stdio};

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

    let result = post(&mut command, &body);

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

fn post(command: &mut Command, body: &str) -> Result<String, String> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("curl: {error}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(body.as_bytes())
            .map_err(|error| format!("curl: {error}"))?;
    }

    let out = child.wait_with_output().map_err(|error| format!("curl: {error}"))?;

    if !out.status.success() {
        let error = String::from_utf8_lossy(&out.stderr);

        return Err(error.lines().next().unwrap_or("curl failed").to_string());
    }

    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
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

    let file = std::env::temp_dir().join(format!(
        "codehead-key-{}-{}",
        std::process::id(),
        crate::engine::new_id()
    ));
    let mut handle = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&file)
        .map_err(|error| format!("key file: {error}"))?;

    writeln!(handle, "Authorization: Bearer {}", key.trim()).map_err(|error| format!("key file: {error}"))?;

    Ok(Some(file))
}
