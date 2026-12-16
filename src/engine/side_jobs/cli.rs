//! Side jobs on the 2 CLIs with a 1-shot mode of their own: `claude -p`, `codex exec`.

use super::{Answer, Ask, Login, TIMEOUT};

/// Read-only tools of a Claude Code side job.
const READ_TOOLS: &str = "Read,Grep,Glob";

/// `claude -p`: 0 settings, 0 MCP, 0 session file; the schema as `--json-schema`.
pub(super) fn claude(login: Login, model: Option<&str>, ask: &Ask) -> Result<Answer, String> {
    let tools = if ask.tools { READ_TOOLS } else { "" };
    let mut command = super::command(login, "claude", ask.dir, &[])?;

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

    // the prompt (a thread's log: maybe tokens) on stdin: 0 argv `ps` shows, 0 E2BIG
    let out = crate::infra::process::run(command, Some(ask.prompt.as_bytes()), TIMEOUT)
        .map_err(|error| format!("claude: {error}"))?;
    if out.timed_out {
        return Err(format!(
            "claude: 0 answer in {} min · try again",
            TIMEOUT.as_secs() / 60
        ));
    }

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

/// Codex's own sandbox in the side jobs' one: read only; inside Seatbelt none (macOS refuses a
/// sandbox in a sandbox), codehead's read-only one stays. codehead's off: Codex's own.
fn nested_sandbox() -> &'static str {
    let seatbelt = matches!(
        crate::infra::sandbox::backend(),
        Ok(crate::infra::sandbox::Backend::Seatbelt(_))
    );

    if seatbelt && crate::infra::config::sandbox().tier != "off" {
        "danger-full-access"
    } else {
        "read-only"
    }
}

/// `codex exec` in a read-only sandbox; the schema as `--output-schema`; its last message.
pub(super) fn codex(login: Login, model: Option<&str>, ask: &Ask) -> Result<String, String> {
    let tmp = crate::infra::paths::Scratch::new("side").map_err(|error| format!("codex: {error}"))?;
    let last = tmp.join("last.txt");
    let mut command = super::command(login, "codex", ask.dir, &[tmp.to_path_buf()])?;

    command.args(crate::engine::accounts::codex_args(login.account));

    command
        .current_dir(ask.dir)
        .args(["exec", "--skip-git-repo-check", "--sandbox", nested_sandbox()]);

    if let Some(schema) = ask.schema {
        let file = tmp.join("schema.json");

        crate::infra::agent_files::write_inside(&tmp, "schema.json", schema.to_string().as_bytes())
            .map_err(|error| format!("codex: {error}"))?;
        command.arg("--output-schema").arg(file);
    }

    if let Some(model) = model {
        command.args(["-m", model]);
    }

    // `-`: the prompt from stdin (0 argv `ps` shows, 0 E2BIG)
    command.arg("--output-last-message").arg(&last).arg("-");
    let prompt = format!("{}\n\n{}", ask.system, ask.prompt);
    let status = crate::infra::process::run(command, Some(prompt.as_bytes()), TIMEOUT)
        .map_err(|error| format!("codex: {error}"));

    // the sandboxed codex wrote TMP: a link there never reads a hidden file into the answer
    let text = crate::infra::agent_files::read_text(&tmp, "last.txt").unwrap_or_default();
    let status = status?;
    if !status.success() && text.trim().is_empty() {
        return Err(if status.timed_out {
            format!("codex: 0 answer in {} min · try again", TIMEOUT.as_secs() / 60)
        } else {
            format!("codex exited with {:?}", status.code)
        });
    }

    Ok(text)
}
