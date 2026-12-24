//! Who sends a host command: every sandbox reaches the host sockets, so each request carries a token.

use std::collections::BTreeMap;
use std::io::Read;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

use serde_json::Value;

/// The env var of an agent's token.
pub(crate) const TOKEN_VAR: &str = "CODEHEAD_TOKEN";

/// The sender of a host command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Owner,
    /// An agent of the host's thread, by name.
    Agent(String),
    /// 0 token, or a token of another thread.
    Anyone,
}

/// The ops an agent sends (its MCP tools, its git and gh shims). The rest: the owner's.
const AGENT_OPS: [&str; 9] = [
    "ping",
    "send",
    "status",
    "tool",
    "file_done",
    "flow_step",
    "flow_suggest",
    "remote",
    "mcp",
];

/// The dir of the keys: hidden in every sandbox.
pub(crate) fn keys_dir() -> PathBuf {
    super::run_dir().join("keys")
}

/// The keys dir, made 0700 when missing.
pub(crate) fn ensure_keys_dir() -> std::io::Result<PathBuf> {
    super::ensure_run_dir().map_err(std::io::Error::other)?;
    let dir = keys_dir();

    if !dir.is_dir() {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    }

    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    Ok(dir)
}

/// The owner's key: made once per run dir (a reboot clears it).
pub(crate) fn owner_key() -> Option<String> {
    let path = ensure_keys_dir().ok()?.join("owner");
    if let Some(key) = read_key(&path) {
        return Some(key);
    }

    // 2 callers at once: the 2nd waits here, then reads the key of the 1st
    let _lock = super::lock(&path.with_extension("lock"), true).ok()?;

    if let Some(key) = read_key(&path) {
        return Some(key);
    }

    let key = random_hex()?;

    super::write_private(&path, key.as_bytes()).ok()?;

    Some(key)
}

fn read_key(path: &Path) -> Option<String> {
    let key = std::fs::read_to_string(path).ok()?;

    Some(key.trim().to_string()).filter(|key| !key.is_empty())
}

/// The token of AGENT on THREAD, kept for the run dir's life: a host that starts again gives the same one.
pub(crate) fn agent_token(thread: &str, agent: &str) -> Option<String> {
    let path = tokens_path(thread)?;
    let _lock = super::lock(&path.with_extension("lock"), true).ok()?;
    let mut tokens = read_tokens(&path);
    if let Some(token) = tokens.get(agent) {
        return Some(token.clone());
    }

    let token = random_hex()?;

    tokens.insert(agent.to_string(), token.clone());
    let text = serde_json::to_string(&tokens).ok()?;

    super::write_private(&path, text.as_bytes()).ok()?;

    Some(token)
}

/// The sender of a request with TOKEN to the host of THREAD.
pub(crate) fn role(thread: &str, token: Option<&str>) -> Role {
    let Some(token) = token.filter(|token| !token.is_empty()) else {
        return Role::Anyone;
    };
    if owner_key().is_some_and(|key| same(&key, token)) {
        return Role::Owner;
    }

    let tokens = tokens_path(thread).map_or_default(|path| read_tokens(&path));

    tokens
        .into_iter()
        .find(|(_, known)| same(known, token))
        .map_or(Role::Anyone, |(agent, _)| Role::Agent(agent))
}

/// REQUEST as ROLE may send it: an agent's gets its own name as the sender. Err: the op is not ROLE's.
pub(crate) fn authorize(role: &Role, mut request: Value) -> Result<Value, String> {
    let op = request["op"].as_str().unwrap_or_default().to_string();

    if let Some(fields) = request.as_object_mut() {
        fields.remove("token");
    }

    match role {
        Role::Owner => Ok(request),
        Role::Anyone if op == "ping" => Ok(request),
        Role::Anyone => Err(format!(
            "{op}: refused, 0 valid token (the owner's or an agent's of this thread)"
        )),
        Role::Agent(name) if AGENT_OPS.contains(&op.as_str()) => {
            let field = if op == "send" { "from" } else { "agent" };

            request[field] = Value::String(name.clone());
            Ok(request)
        }
        Role::Agent(name) => Err(format!("{op}: an op of the owner, not of agent {name}")),
    }
}

/// KEY: the owner key of the box that runs THREAD's host. None: its host runs here.
pub(crate) fn keep_box_key(thread: &str, key: Option<&str>) -> Result<(), String> {
    let path = thread_key_file(thread, "box").ok_or_else(|| format!("{thread}: 0 keys dir"))?;

    match key.filter(|key| !key.is_empty()) {
        Some(key) => {
            super::write_private(&path, key.as_bytes()).map_err(|error| format!("{}: {error}", path.display()))
        }
        None => match std::fs::remove_file(&path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(format!("{}: {error}", path.display())),
            _ => Ok(()),
        },
    }
}

/// The token this process sends to THREAD's host: an agent's (its env), else the owner key of the host's machine.
fn client_token(thread: &str) -> Option<String> {
    // tests: the owner of their own run dir (an agent's token in the env is another host's)
    let agent = if cfg!(test) {
        None
    } else {
        std::env::var(TOKEN_VAR).ok().filter(|token| !token.is_empty())
    };

    agent
        .or_else(|| read_key(&thread_key_file(thread, "box")?))
        .or_else(owner_key)
}

/// COMMAND to THREAD's host with this process's token.
pub(crate) fn signed(thread: &str, command: &Value) -> Value {
    let mut command = command.clone();

    if let (Some(fields), Some(token)) = (command.as_object_mut(), client_token(thread)) {
        fields.insert("token".into(), Value::String(token));
    }

    command
}

fn tokens_path(thread: &str) -> Option<PathBuf> {
    thread_key_file(thread, "json")
}

/// The file of THREAD with EXTENSION in the keys dir. None: THREAD is not an id.
fn thread_key_file(thread: &str, extension: &str) -> Option<PathBuf> {
    let safe = !thread.is_empty()
        && thread
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || letter == '-');

    safe.then(|| {
        ensure_keys_dir()
            .ok()
            .map(|dir| dir.join(format!("{thread}.{extension}")))
    })
    .flatten()
}

fn read_tokens(path: &std::path::Path) -> BTreeMap<String, String> {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// 128 random bits as hex.
pub(crate) fn random_hex() -> Option<String> {
    let mut bytes = [0u8; 16];

    std::fs::File::open("/dev/urandom").ok()?.read_exact(&mut bytes).ok()?;

    Some(bytes.iter().fold(String::new(), |mut hex, byte| {
        use std::fmt::Write;

        let _ = write!(hex, "{byte:02x}");

        hex
    }))
}

/// Constant time: a token's prefix never answers faster.
fn same(known: &str, given: &str) -> bool {
    known.len() == given.len()
        && known
            .bytes()
            .zip(given.bytes())
            .fold(0u8, |diff, (left, right)| diff | (left ^ right))
            == 0
}

#[cfg(test)]
#[path = "auth_tests.rs"]
mod tests;
