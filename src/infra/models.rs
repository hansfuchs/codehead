//! The harnesses' own model lists: read in a background thread, kept per login, 0 model known by codehead itself.

use crate::infra::process::Detached;
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Write;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::engine::accounts::harness_of_key;

/// A model of a harness: ID goes into the agent (`codex/<id>`), NAME is the detail of its row.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Model {
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// The model an alias runs: `opus` → `claude-opus-5-6`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exact: Option<String>,
    /// The model its provider names as the successor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upgrade: Option<String>,
}

/// The models of 1 login (`codex`, `codex@work`) at a time (unix seconds).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub at: u64,
    pub models: Vec<Model>,
}

/// The lists by login.
pub(crate) type Lists = HashMap<String, Entry>;

/// Most time a probe gets; its process goes in every case.
pub(crate) const TIMEOUT: Duration = Duration::from_secs(15);

thread_local! {
    /// The lists as drawn: 0 disk reads per frame. The UI runs on 1 thread, a test has its own.
    static SHOWN: RefCell<Option<Lists>> = const { RefCell::new(None) };
}

fn path() -> std::path::PathBuf {
    crate::engine::data_dir().join("models.json")
}

/// Every cached list.
pub(crate) fn load() -> Lists {
    std::fs::read(path())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// READ on the lists as drawn (UI thread). READ may read them again.
pub(crate) fn with_shown<T>(read: impl FnOnce(&Lists) -> T) -> T {
    SHOWN.with(|shown| {
        if shown.borrow().is_none() {
            shown.replace(Some(load()));
        }

        read(shown.borrow().as_ref().unwrap_or(&Lists::new()))
    })
}

/// ENTRY is LOGIN's list from now on (UI thread). Returns the one before.
pub(crate) fn show(login: &str, entry: Entry) -> Option<Entry> {
    SHOWN.with_borrow_mut(|lists| lists.get_or_insert_with(load).insert(login.to_string(), entry))
}

/// Claude Code's models, of its own login before an account's.
fn shown_claude(lists: &Lists) -> &[Model] {
    lists
        .iter()
        .filter(|(login, _)| harness_of_key(login) == "claude")
        .min_by_key(|(login, _)| login.as_str())
        .map_or(&[], |(_, entry)| &entry.models)
}

/// The model Claude Code runs for ALIAS. None: 0 list yet, or 0 alias.
pub(crate) fn exact(alias: &str) -> Option<String> {
    with_shown(|lists| {
        shown_claude(lists)
            .iter()
            .find(|model| model.id == alias)?
            .exact
            .clone()
    })
}

/// Claude Code's aliases: the owner's `models` setting, else its list's, else the ones known without a list.
pub(crate) fn claude_aliases() -> Vec<String> {
    if let Some(set) = crate::infra::config::models_override() {
        return set;
    }

    let mut listed: Vec<String> =
        with_shown(|lists| shown_claude(lists).iter().map(|model| model.id.clone()).collect());

    listed.retain(|id| id != "default");

    if listed.is_empty() {
        return ["fable", "opus", "sonnet", "haiku"].map(String::from).to_vec();
    }

    listed
}

/// LOGIN's list, read with READ and kept. Another window's fresh one counts, unless FORCE.
pub(crate) fn refresh(login: &str, force: bool, read: fn(&str) -> Result<Vec<Model>, String>) -> Result<Entry, String> {
    if !force && let Some(entry) = load().remove(login).filter(|entry| fresh(login, entry)) {
        return Ok(entry);
    }

    read(login).map(|models| store(login, models))
}

/// MODELS of LOGIN into the cache (now).
pub(crate) fn store(login: &str, models: Vec<Model>) -> Entry {
    // 2 logins read at once: neither drops the other's list
    static WRITES: Mutex<()> = Mutex::new(());

    let _guard = WRITES.lock();
    let mut all = load();
    let entry = Entry {
        at: crate::engine::now_secs(),
        models: models.into_iter().filter_map(checked).collect(),
    };

    all.insert(login.to_string(), entry.clone());

    if let Ok(bytes) = serde_json::to_vec_pretty(&all) {
        let _ = crate::engine::write_atomic(&path(), &bytes);
    }

    entry
}

/// MODEL, if its ids are safe as a CLI argument and in 1 line of a file.
fn checked(mut model: Model) -> Option<Model> {
    let safe =
        |id: &String| !id.is_empty() && !id.starts_with('-') && id.len() <= 200 && !id.contains(char::is_control);

    model.exact = model.exact.filter(safe);
    model.upgrade = model.upgrade.filter(safe);

    safe(&model.id).then_some(model)
}

/// ENTRY needs 0 new read yet. The hourly check finds a list of the check before it stale.
pub(crate) fn fresh(login: &str, entry: &Entry) -> bool {
    let max_age = match harness_of_key(login) {
        "claude" | "codex" | "opencode" => Duration::from_mins(50),
        // a probe session of an ACP agent takes seconds
        _ => Duration::from_hours(24),
    };

    crate::engine::now_secs().saturating_sub(entry.at) < max_age.as_secs()
}

/// Claude Code's rows for the form: ALIASES with the model each runs, then every exact id of LISTED.
pub(crate) fn claude(aliases: Vec<String>, listed: &[Model]) -> Vec<Model> {
    let exact = |alias: &str| listed.iter().find(|model| model.id == alias)?.exact.clone();

    let mut models: Vec<Model> = aliases
        .into_iter()
        .map(|id| Model {
            name: exact(&id).unwrap_or_default(),
            id,
            ..Default::default()
        })
        .collect();

    for id in listed.iter().filter_map(|model| model.exact.clone()) {
        if !models.iter().any(|model| model.id == id) {
            models.push(Model {
                name: format!("{} · pinned", crate::domain::agents::model_name(&id)),
                id,
                ..Default::default()
            });
        }
    }

    models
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
                ..Default::default()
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

/// A running CLI that takes and gives 1 JSON message per line. Dropped: its process goes.
pub(super) struct Talk {
    child: Child,
    stdin: ChildStdin,
    messages: mpsc::Receiver<String>,
    deadline: Instant,
    calls: u64,
    dir: crate::infra::paths::Scratch,
}

impl Drop for Talk {
    fn drop(&mut self) {
        crate::infra::process::end_group(&mut self.child, Duration::from_millis(500));
    }
}

impl Talk {
    pub(super) fn start(mut command: Command, timeout: Duration) -> Result<Talk, String> {
        let dir = isolate(&mut command)?;
        let (mut child, messages) = spawn(command, &dir, true, &[])?;
        let stdin = child.stdin.take().ok_or("0 stdin")?;

        Ok(Talk {
            child,
            stdin,
            messages,
            deadline: Instant::now() + timeout,
            calls: 0,
            dir,
        })
    }

    pub(super) fn send(&mut self, message: &Value) -> Result<(), String> {
        writeln!(self.stdin, "{message}")
            .and_then(|()| self.stdin.flush())
            .map_err(|error| format!("stdin: {error}"))
    }

    /// The 1st message PICK takes, the others skipped.
    pub(super) fn until<T>(&self, pick: impl Fn(&Value) -> Option<T>) -> Result<T, String> {
        let picked = |line: String| serde_json::from_str(&line).ok().and_then(|message| pick(&message));

        std::iter::repeat_with(|| self.line())
            .find_map(|line| line.map(picked).transpose())
            .unwrap_or_else(|| Err("0 answer".into()))
    }

    fn line(&self) -> Result<String, String> {
        let left = self.deadline.saturating_duration_since(Instant::now());

        self.messages.recv_timeout(left).map_err(|error| match error {
            mpsc::RecvTimeoutError::Timeout => "0 answer in time · try again".into(),
            mpsc::RecvTimeoutError::Disconnected => "the agent quit".into(),
        })
    }

    /// The result of JSON-RPC METHOD.
    pub(super) fn call(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        self.calls += 1;
        let id = self.calls;
        let answers = |message: &Value| message["id"].as_u64() == Some(id) && message.get("method").is_none();

        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
            .and_then(|()| self.until(|message| answers(message).then(|| message.clone())))
            .and_then(|message| match message.get("error") {
                Some(error) => Err(error["message"].as_str().unwrap_or("error").to_string()),
                None => Ok(message["result"].clone()),
            })
            .map_err(|error| format!("{method}: {error}"))
    }
}

/// ACP probe: CMD, `initialize`, `session/new` (temp dir, 0 MCP servers), the session's models.
pub(crate) fn acp(cmd: &[String], timeout: Duration) -> Result<Vec<Model>, String> {
    let (bin, args) = cmd.split_first().ok_or("empty command")?;
    let mut command = Command::new(bin);

    command.args(args);
    let mut talk = Talk::start(command, timeout)?;
    let init = json!({"protocolVersion": 1, "clientCapabilities": {"fs": {"readTextFile": false, "writeTextFile": false}, "terminal": false},
        "clientInfo": {"name": "codehead", "version": crate::infra::update::VERSION}});

    talk.call("initialize", &init)?;
    let session = json!({"cwd": &*talk.dir, "mcpServers": []});

    Ok(session_models(&talk.call("session/new", &session)?))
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
                ..Default::default()
            })
        })
        .collect()
}
