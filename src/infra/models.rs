//! Model lists of the harnesses for the agent form, probed in a background thread and kept for [`MAX_AGE`].

use crate::infra::process::Detached;
use std::collections::HashMap;
use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::engine::harnesses::{self, Drive};

/// A model of a harness: ID goes into the agent (`codex/<id>`), NAME is the detail of its row.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Model {
    pub id: String,
    #[serde(default)]
    pub name: String,
}

/// The models of 1 harness at a time (unix seconds).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub at: u64,
    pub models: Vec<Model>,
}

/// A cached list older than this: read again.
pub(crate) const MAX_AGE: Duration = Duration::from_hours(24);
/// Most time a probe gets; its process goes in every case.
pub(crate) const TIMEOUT: Duration = Duration::from_secs(15);

/// Exact ids of the Claude Code aliases (current family).
pub(crate) const CLAUDE_IDS: [(&str, &str); 4] = [
    ("fable", "claude-fable-5-2"),
    ("opus", "claude-opus-5-5"),
    ("sonnet", "claude-sonnet-5-5"),
    ("haiku", "claude-haiku-5-5"),
];

fn path() -> std::path::PathBuf {
    crate::engine::data_dir().join("models.json")
}

/// Every cached list, by harness.
pub(crate) fn load() -> HashMap<String, Entry> {
    std::fs::read(path())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// MODELS of HARNESS into the cache (now).
pub(crate) fn store(harness: &str, models: &[Model]) -> Entry {
    let mut all = load();
    let entry = Entry {
        at: crate::engine::now_secs(),
        models: models.to_vec(),
    };

    all.insert(harness.to_string(), entry.clone());
    let file = path();

    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }

    if let Ok(bytes) = serde_json::to_vec_pretty(&all) {
        let tmp = file.with_extension(format!("{}.tmp", std::process::id()));

        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(tmp, file);
        }
    }

    entry
}

/// E is younger than [`MAX_AGE`].
pub(crate) fn fresh(entry: &Entry) -> bool {
    crate::engine::now_secs().saturating_sub(entry.at) < MAX_AGE.as_secs()
}

/// Claude Code: `default`, the ALIASES (exact id as name), then the exact ids.
pub(crate) fn claude(aliases: &[String]) -> Vec<Model> {
    let exact = |short: &str| CLAUDE_IDS.iter().find(|(name, _)| *name == short).map(|(_, id)| *id);
    let mut models = vec![Model {
        id: "default".into(),
        name: "settings.json model".into(),
    }];

    for short in aliases {
        models.push(Model {
            id: short.clone(),
            name: exact(short).map_or_else(|| crate::domain::agents::model_name(short), String::from),
        });
    }

    for (_, id) in CLAUDE_IDS {
        if !models.iter().any(|model| model.id == id) {
            models.push(Model {
                id: id.into(),
                name: format!("{} · pinned", crate::domain::agents::model_name(id)),
            });
        }
    }

    models
}

/// The models of HARNESS, read now (slow: a CLI or a probe). Claude Code: the fixed list.
pub(crate) fn read(harness: &str) -> Result<Vec<Model>, String> {
    let harness = harnesses::get(harness).ok_or_else(|| format!("unknown harness {harness}"))?;

    let probe = || {
        harnesses::acp_command(harness, None)
            .ok_or_else(|| "0 ACP command".to_string())
            .and_then(|command| acp(&command, TIMEOUT))
    };

    match (harness.name, &harness.drive) {
        ("claude", _) | (_, Drive::Claude) => Ok(claude_models()),
        ("codex", _) => codex_models(),
        ("opencode", _) => {
            let own = match run(&["opencode".into(), "models".into()], TIMEOUT).map(|text| lines(&text)) {
                Ok(models) if !models.is_empty() => Ok(models),
                _ => probe(),
            };

            with_endpoints(own)
        }
        _ => probe(),
    }
}

/// Codex's models: its own home's list, else a codex account's (an owner on accounts only has 0 in `~/.codex`).
fn codex_models() -> Result<Vec<Model>, String> {
    let accounts = crate::engine::accounts::names("codex");
    let homes = std::iter::once(crate::infra::config::home().join(".codex"))
        .chain(accounts.iter().map(|name| crate::engine::accounts::dir("codex", name)));

    for home in homes {
        let cached = std::fs::read_to_string(home.join("models_cache.json")).map_or_default(|text| codex_cache(&text));
        if !cached.is_empty() {
            return Ok(cached);
        }
    }

    Err("0 models in ~/.codex/models_cache.json: run `codex` once".into())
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

/// Claude Code's ACP adapters: the 1st on PATH answers the probe.
pub(crate) const CLAUDE_ACP: [&str; 2] = ["claude-agent-acp", "claude-code-acp"];

/// Claude Code's list comes from a probe: 0 `models` setting, an ACP adapter on PATH.
pub(crate) fn claude_probes() -> bool {
    crate::infra::config::models_override().is_none() && CLAUDE_ACP.iter().any(|bin| crate::infra::paths::on_path(bin))
}

/// Claude Code's models: the `models` setting, else its ACP adapter's session models, else the aliases.
fn claude_models() -> Vec<Model> {
    if let Some(set) = crate::infra::config::models_override() {
        return claude(&set);
    }

    let probed = CLAUDE_ACP
        .iter()
        .find(|bin| crate::infra::paths::on_path(bin))
        .and_then(|bin| acp(&[(*bin).to_string()], TIMEOUT).ok())
        .filter(|models| !models.is_empty());

    // the form puts its own `default` row first
    match probed {
        Some(models) => models.into_iter().filter(|model| model.id != "default").collect(),
        None => claude(&crate::infra::config::models()),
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
            name: String::new(),
        })
        .collect()
}

/// The models of a `session/new` result: config option `model` (grouped or flat), else `models.availableModels[]`.
pub(crate) fn session_models(result: &Value) -> Vec<Model> {
    let opt = result["configOptions"].as_array().and_then(|options| {
        options
            .iter()
            .find(|option| option["id"] == "model" || option["category"] == "model")
    });
    if let Some(option) = opt {
        return option_models(option);
    }

    result["models"]["availableModels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|model| {
            Some(Model {
                id: model["modelId"].as_str()?.into(),
                name: model["name"].as_str().unwrap_or_default().into(),
            })
        })
        .collect()
}

/// SIGTERM to the process group of CHILD, a short grace, SIGKILL, reaped.
pub(crate) fn end(mut child: Child) {
    crate::infra::process::end_group(&mut child, Duration::from_millis(500));
}

/// Spawn CMD in its own process group in DIR, stdout as lines over a channel.
pub(crate) fn spawn(
    mut command: Command,
    dir: &std::path::Path,
    stdin: bool,
    envs: &[(String, String)],
) -> Result<(Child, mpsc::Receiver<String>), String> {
    let name = command.get_program().to_string_lossy().into_owned();
    let mut child = command
        .envs(envs.iter().map(|(key, value)| (key, value)))
        .current_dir(dir)
        .stdin(if stdin { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .detached()
        .spawn()
        .map_err(|error| format!("{name}: {error}"))?;
    let out = child.stdout.take().ok_or("0 stdout")?;
    let (tx, rx) = mpsc::channel();

    std::thread::spawn(move || {
        crate::infra::process::each_line(out, |line| {
            let _ = tx.send(line.trim_end_matches(['\n', '\r']).to_string());
        });
    });

    Ok((child, rx))
}

/// Runs a probe in a new dir of its own: a harness loads its cwd's config, and agents write the shared temp dir.
pub(crate) fn isolate(command: &mut Command) -> Result<crate::infra::paths::Scratch, String> {
    let dir = crate::infra::paths::Scratch::new("probe").map_err(|error| error.to_string())?;

    command.current_dir(&*dir).env("OPENCODE_DISABLE_PROJECT_CONFIG", "1");

    Ok(dir)
}

/// COMMAND as a probe (`isolate`), INPUT on stdin, WAIT at most.
pub(crate) fn probe(
    mut command: Command,
    input: Option<&[u8]>,
    wait: Duration,
) -> Result<crate::infra::process::Finished, String> {
    let _dir = isolate(&mut command)?;

    crate::infra::process::run(command, input, wait)
}

fn probe_spawn(
    cmd: &[String],
    stdin: bool,
) -> Result<(Child, mpsc::Receiver<String>, crate::infra::paths::Scratch), String> {
    let (bin, args) = cmd.split_first().ok_or("empty command")?;
    let mut command = Command::new(bin);

    command.args(args);
    let dir = isolate(&mut command)?;
    let (child, rx) = spawn(command, &dir, stdin, &[])?;

    Ok((child, rx, dir))
}

/// Stdout of CMD (max. TIMEOUT), as a probe; the process goes in every case.
fn run(cmd: &[String], timeout: Duration) -> Result<String, String> {
    let (bin, args) = cmd.split_first().ok_or("empty command")?;
    let mut command = Command::new(bin);

    command.args(args);

    // a failed run's text never becomes model ids (cached for a day)
    probe(command, None, timeout)?.text(bin, timeout)
}

/// The result of request ID from the lines of RX (other messages: skipped), until DEADLINE.
fn answer(rx: &mpsc::Receiver<String>, id: u64, deadline: Instant) -> Result<Value, String> {
    loop {
        let line = match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(line) => line,
            Err(mpsc::RecvTimeoutError::Timeout) => return Err("0 answer in time · try again".into()),
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err("the agent quit".into()),
        };
        let Ok(value) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if value["id"].as_u64() != Some(id) || value.get("method").is_some() {
            continue;
        }

        if let Some(error) = value.get("error") {
            return Err(error["message"].as_str().unwrap_or("error").to_string());
        }

        return Ok(value["result"].clone());
    }
}

/// ACP probe: CMD, `initialize`, `session/new` (temp dir, 0 MCP servers), the session's models.
pub(crate) fn acp(cmd: &[String], timeout: Duration) -> Result<Vec<Model>, String> {
    let (mut child, rx, dir) = probe_spawn(cmd, true)?;
    let mut stdin = child.stdin.take();
    let deadline = Instant::now() + timeout;

    let mut send = |value: Value| -> Result<(), String> {
        let writer = stdin.as_mut().ok_or("0 stdin")?;

        writeln!(writer, "{value}")
            .and_then(|()| writer.flush())
            .map_err(|error| format!("stdin: {error}"))
    };

    let res = (|| {
        let init = json!({"protocolVersion": 1, "clientCapabilities": {"fs": {"readTextFile": false, "writeTextFile": false}, "terminal": false},
            "clientInfo": {"name": "codehead", "version": crate::infra::update::VERSION}});

        send(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": init}))?;
        answer(&rx, 1, deadline).map_err(|error| format!("initialize: {error}"))?;
        send(json!({"jsonrpc": "2.0", "id": 2, "method": "session/new", "params": {"cwd": &*dir, "mcpServers": []}}))?;
        let result = answer(&rx, 2, deadline).map_err(|error| format!("session/new: {error}"))?;
        let models = session_models(&result);

        if models.is_empty() {
            Err("the session lists 0 models".to_string())
        } else {
            Ok(models)
        }
    })();

    drop(stdin);
    end(child);

    res
}

#[cfg(test)]
#[path = "models_tests.rs"]
mod tests;

fn option_models(option: &Value) -> Vec<Model> {
    option["options"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|item| {
            item["options"]
                .as_array()
                .map_or_else(|| vec![item], |group| group.iter().collect())
        })
        .filter_map(|model| {
            Some(Model {
                id: model["value"].as_str()?.into(),
                name: model["name"].as_str().unwrap_or_default().into(),
            })
        })
        .collect()
}
