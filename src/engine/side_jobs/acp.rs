//! A side job as 1 ACP session: `initialize`, `session/new` in the job's dir (0 MCP servers), the
//! model, 1 `session/prompt`; the agent's message chunks are the answer. Permission requests:
//! reads allowed for a job with tools, everything else rejected. The process goes in every case.

use std::io::Write;
use std::sync::mpsc;
use std::time::Instant;

use serde_json::{Value, json};

use super::{Ask, TIMEOUT};

/// Tool kinds a read-only job may run.
const READ_KINDS: [&str; 3] = ["read", "search", "fetch"];

pub(super) fn ask(
    harness: &crate::engine::harnesses::Harness,
    command: &[String],
    model: Option<&str>,
    ask: &Ask,
) -> Result<String, String> {
    let envs = opencode_env(command, model);
    let (bin, args) = command.split_first().ok_or("empty command")?;
    let mut sandboxed = super::command(harness, bin, ask.dir, &[])?;

    sandboxed.args(args);
    let (mut child, rx) = crate::infra::models::spawn(sandboxed, ask.dir, true, &envs)?;
    let stdin = child.stdin.take();
    let mut session = Session {
        stdin,
        rx,
        deadline: Instant::now() + TIMEOUT,
        text: String::new(),
        read: ask.tools,
    };

    let result = session.run(model, ask);

    drop(session.stdin.take());
    crate::infra::models::end(child);

    result
}

/// An `OpenCode` session on an endpoint's model (`llamacpp/local-model`): its provider config.
fn opencode_env(command: &[String], model: Option<&str>) -> Vec<(String, String)> {
    let opencode = command.first().is_some_and(|bin| bin.ends_with("opencode"));

    let slug: String = model
        .unwrap_or_default()
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '-'
            }
        })
        .collect();

    let file = crate::engine::data_dir()
        .join("opencode")
        .join(format!("side-{slug}.json"));

    opencode
        .then(|| crate::engine::endpoints::opencode_env(model, &[], &file))
        .flatten()
        .map_or_default(|file| vec![("OPENCODE_CONFIG".to_string(), file.display().to_string())])
}

struct Session {
    stdin: Option<std::process::ChildStdin>,
    rx: mpsc::Receiver<String>,
    deadline: Instant,
    text: String,
    /// The job may read files.
    read: bool,
}

impl Session {
    fn run(&mut self, model: Option<&str>, ask: &Ask) -> Result<String, String> {
        let init = json!({"protocolVersion": 1, "clientCapabilities": {"fs": {"readTextFile": false, "writeTextFile": false}, "terminal": false},
            "clientInfo": {"name": "codehead", "version": crate::infra::update::VERSION}});

        self.call(1, "initialize", &init)
            .map_err(|error| format!("initialize: {error}"))?;
        let session = self
            .call(2, "session/new", &json!({"cwd": ask.dir, "mcpServers": []}))
            .map_err(|error| format!("session/new: {error}"))?;
        let sid = session["sessionId"]
            .as_str()
            .ok_or("session/new: 0 sessionId")?
            .to_string();

        if let Some(model) = model {
            self.model(&sid, &session, model)?;
        }

        let text = format!("{}\n\n{}", ask.system, super::with_schema(ask.prompt, ask.schema));
        let prompt = json!({"sessionId": sid, "prompt": [{"type": "text", "text": text}]});
        let result = self
            .call(4, "session/prompt", &prompt)
            .map_err(|error| format!("session/prompt: {error}"))?;

        match result["stopReason"].as_str() {
            Some("refusal") => Err("the agent refused".into()),
            Some("cancelled") => Err("the agent cancelled".into()),
            _ => Ok(std::mem::take(&mut self.text)),
        }
    }

    /// MODEL for session SID: config option `model` where the session lists it, else
    /// `session/set_model`.
    fn model(&mut self, sid: &str, session: &Value, model: &str) -> Result<(), String> {
        let options = session["configOptions"]
            .as_array()
            .is_some_and(|options| options.iter().any(|option| option["id"] == "model"));

        let result = if options {
            self.call(
                3,
                "session/set_config_option",
                &json!({"sessionId": sid, "configId": "model", "value": model}),
            )
        } else {
            self.call(3, "session/set_model", &json!({"sessionId": sid, "modelId": model}))
        };

        result.map(|_| ()).map_err(|error| format!("model {model}: {error}"))
    }

    fn send(&mut self, value: &Value) -> Result<(), String> {
        let writer = self.stdin.as_mut().ok_or("0 stdin")?;

        writeln!(writer, "{value}")
            .and_then(|()| writer.flush())
            .map_err(|error| format!("stdin: {error}"))
    }

    /// Request ID: its result. Updates and requests of the agent meanwhile get handled.
    fn call(&mut self, id: u64, method: &str, params: &Value) -> Result<Value, String> {
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;

        let mut result = None;

        while result.is_none() {
            result = self.step(id)?;
        }

        Ok(result.unwrap_or_default())
    }

    /// The next line of the agent: Some(result) of request ID; None: another message (handled).
    fn step(&mut self, id: u64) -> Result<Option<Value>, String> {
        let wait = self.deadline.saturating_duration_since(Instant::now());

        let line = match self.rx.recv_timeout(wait) {
            Ok(line) => line,
            Err(mpsc::RecvTimeoutError::Timeout) => return Err(format!("0 answer in {} s", TIMEOUT.as_secs())),
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err("the agent quit".into()),
        };

        let Ok(value) = serde_json::from_str::<Value>(&line) else {
            return Ok(None);
        };

        if value.get("method").is_some() {
            self.incoming(&value)?;
            return Ok(None);
        }

        if value["id"].as_u64() != Some(id) {
            return Ok(None);
        }

        if let Some(error) = value.get("error") {
            return Err(error["message"].as_str().unwrap_or("error").to_string());
        }

        Ok(Some(value["result"].clone()))
    }

    /// A notification or request of the agent.
    fn incoming(&mut self, value: &Value) -> Result<(), String> {
        let params = &value["params"];

        match value["method"].as_str().unwrap_or_default() {
            "session/update" => {
                self.update(&params["update"]);
                Ok(())
            }
            "session/request_permission" => {
                let read = READ_KINDS.contains(&params["toolCall"]["kind"].as_str().unwrap_or_default());
                let outcome = permission(params, self.read && read);

                self.send(&json!({"jsonrpc": "2.0", "id": value["id"], "result": {"outcome": outcome}}))
            }
            _ if value.get("id").is_some() => self.send(
                &json!({"jsonrpc": "2.0", "id": value["id"], "error": {"code": -32601, "message": "codehead side job: read-only"}}),
            ),
            _ => Ok(()),
        }
    }

    /// The text of an agent message chunk UPDATE goes into the answer.
    fn update(&mut self, update: &Value) {
        if update["sessionUpdate"] != "agent_message_chunk" {
            return;
        }

        if let Some(chunk) = update["content"]["text"].as_str() {
            self.text.push_str(chunk);
        }
    }
}

/// The outcome of a permission request with PARAMS: ALLOW → the 1st allow option, else the 1st
/// reject option, else cancelled.
pub(super) fn permission(params: &Value, allow: bool) -> Value {
    let options = params["options"].as_array().cloned().unwrap_or_default();
    let prefix = if allow { "allow" } else { "reject" };

    options
        .iter()
        .find(|option| option["kind"].as_str().is_some_and(|kind| kind.starts_with(prefix)))
        .and_then(|option| option["optionId"].as_str())
        .map_or_else(
            || json!({"outcome": "cancelled"}),
            |id| json!({"outcome": "selected", "optionId": id}),
        )
}
