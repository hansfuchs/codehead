//! Side jobs on the 2 CLIs with a 1-shot mode of their own: `claude -p`, `codex exec`.

use std::process::{Command, Stdio};

use super::{Answer, Ask};

/// Read-only tools of a Claude Code side job.
const READ_TOOLS: &str = "Read,Grep,Glob";

/// `claude -p`: 0 settings, 0 MCP, 0 session file; the schema as `--json-schema`.
pub(super) fn claude(model: Option<&str>, ask: &Ask) -> Result<Answer, String> {
    let tools = if ask.tools { READ_TOOLS } else { "" };
    let mut command = Command::new("claude");

    command.current_dir(ask.dir).args(["-p", "--tools", tools]);

    if ask.tools {
        command.args(["--allowedTools", READ_TOOLS]);
    }

    command.args([
        "--strict-mcp-config",
        "--setting-sources",
        "",
        "--disable-slash-commands",
        "--no-session-persistence",
    ]);

    if let Some(model) = model {
        command.args(["--model", model]);
    }

    command.args(["--system-prompt", ask.system, "--output-format", "json"]);

    if let Some(schema) = ask.schema {
        command.args(["--json-schema", &schema.to_string()]);
    }

    let out = command
        .arg(ask.prompt)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|error| format!("claude: {error}"))?;

    claude_answer(&String::from_utf8_lossy(&out.stdout), ask.schema.is_some())
}

/// The answer in `claude -p --output-format json` output OUT.
pub(super) fn claude_answer(out: &str, structured: bool) -> Result<Answer, String> {
    let value: serde_json::Value = serde_json::from_str(out).map_err(|error| format!("claude: {error}"))?;
    let text = value["result"].as_str().unwrap_or_default().to_string();

    if value["is_error"] == true {
        return Err(text.lines().next().unwrap_or("claude failed").to_string());
    }

    if !structured {
        return super::answer(text, false);
    }

    match &value["structured_output"] {
        data @ serde_json::Value::Object(_) => Ok(Answer {
            text,
            data: Some(data.clone()),
        }),
        _ => super::answer(text, true),
    }
}

/// `codex exec` in a read-only sandbox; the schema as `--output-schema`; its last message.
pub(super) fn codex(model: Option<&str>, ask: &Ask) -> Result<String, String> {
    let tmp = std::env::temp_dir().join(format!(
        "codehead-side-{}-{}",
        std::process::id(),
        crate::engine::new_id()
    ));

    std::fs::create_dir_all(&tmp).map_err(|error| format!("codex: {error}"))?;
    let last = tmp.join("last.txt");
    let mut command = Command::new("codex");

    command
        .current_dir(ask.dir)
        .args(["exec", "--skip-git-repo-check", "--sandbox", "read-only"]);

    if let Some(schema) = ask.schema {
        let file = tmp.join("schema.json");

        std::fs::write(&file, schema.to_string()).map_err(|error| format!("codex: {error}"))?;
        command.arg("--output-schema").arg(file);
    }

    if let Some(model) = model {
        command.args(["-m", model]);
    }

    let status = command
        .arg("--output-last-message")
        .arg(&last)
        .arg(format!("{}\n\n{}", ask.system, ask.prompt))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| format!("codex: {error}"));
    let text = std::fs::read_to_string(&last).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&tmp);
    let status = status?;

    if !status.success() && text.trim().is_empty() {
        return Err(format!("codex exited with {status}"));
    }

    Ok(text)
}
