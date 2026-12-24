//! MCP servers whose OAuth sign-in codehead holds: the host forwards the calls, so 0 token enters a sandbox.

mod http;
mod oauth;
mod relay;
mod sign_in;

use serde_json::{Value, json};

use crate::engine::servers::{self, Server};

pub(crate) use relay::main as relay_main;
pub(crate) use sign_in::main as login_main;

/// A tool call may run long (a search, an export): the host waits this long for its answer.
pub(crate) const CALL_SECONDS: u64 = 600;

/// SERVER has codehead's sign-in.
pub(crate) fn signed_in(server: &Server) -> bool {
    oauth::signed_in(server)
}

/// The sign-in of SERVER gone.
pub(crate) fn sign_out(name: &str) {
    oauth::forget(name);
}

/// The sign-in of server OLD goes on under its new name.
pub(crate) fn rename_sign_in(old: &str, new: &str) {
    oauth::rename(old, new);
}

/// A server that only other spaces list is out of reach: the thread's sessions leave it out too.
fn in_space(name: &str, spaces: &[crate::domain::spaces::Space], space: Option<&str>) -> Result<(), String> {
    if crate::domain::spaces::tool_reaches(spaces, name, space) {
        Ok(())
    } else {
        Err(format!("{name}: a server of another space"))
    }
}

/// Host op `mcp` of THREAD: posts MESSAGE to the server. Reply: the server's messages and its session id.
pub(crate) fn forward(thread: &str, request: &Value) -> Value {
    match call(thread, request) {
        Ok((messages, session)) => json!({"ok": true, "messages": messages, "session": session}),
        Err(error) => json!({"ok": false, "error": error}),
    }
}

fn call(thread: &str, request: &Value) -> Result<(Vec<Value>, String), String> {
    let name = request["server"].as_str().unwrap_or_default();
    let server = servers::all()
        .into_iter()
        .find(|server| server.name == name && server.oauth)
        .ok_or_else(|| format!("{name}: 0 codehead server with OAuth sign-in"))?;

    // an agent reaches only the servers its profile lists; the owner (0 agent) every one
    if let Some(agent) = request["agent"].as_str() {
        let listed =
            crate::engine::roster::get(agent).is_some_and(|profile| profile.mcp.iter().any(|listed| listed == name));
        if !listed {
            return Err(format!(
                "{name}: not a server of agent {agent} (settings › mcp servers › g)"
            ));
        }

        let thread = crate::engine::store::load(thread).ok_or("the thread is gone")?;

        in_space(name, &crate::domain::spaces::all(), thread.space.as_deref())?;
    }

    let session = request["session"].as_str().filter(|session| !session.is_empty());

    exchange(&server, &request["message"].to_string(), session)
}

/// The server's messages and its session id. A token the server refuses (401): 1 refresh, 1 more try.
pub(crate) fn exchange(server: &Server, body: &str, session: Option<&str>) -> Result<(Vec<Value>, String), String> {
    let token = oauth::access_token(server, None)?;
    let mut reply = post(server, &token, body, session)?;

    if reply.status == 401 {
        let renewed = oauth::access_token(server, Some(&token))?;

        reply = post(server, &renewed, body, session)?;
    }

    if !reply.ok() {
        let excerpt: String = reply.body.chars().take(300).collect();

        return Err(format!("{}: HTTP {} {}", server.name, reply.status, excerpt.trim()));
    }

    let session = reply
        .header("mcp-session-id")
        .map(String::from)
        .or_else(|| session.map(String::from))
        .unwrap_or_default();

    Ok((messages_of(&reply.body), session))
}

fn post(server: &Server, token: &str, body: &str, session: Option<&str>) -> Result<http::Reply, String> {
    let url = server.url.as_deref().ok_or_else(|| format!("{}: 0 URL", server.name))?;
    let mut headers = vec![
        "Content-Type: application/json".to_string(),
        "Accept: application/json, text/event-stream".to_string(),
        format!("Authorization: Bearer {token}"),
    ];

    if let Some(id) = session {
        headers.push(format!("Mcp-Session-Id: {id}"));
    }

    http::request("POST", url, &headers, Some(body), CALL_SECONDS)
}

/// BODY is 1 object, a batch, or the events of a stream (an event's `data:` lines joined).
pub(crate) fn messages_of(body: &str) -> Vec<Value> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    match serde_json::from_str::<Value>(trimmed) {
        Ok(Value::Array(batch)) => return batch,
        Ok(message) => return vec![message],
        Err(_) => {}
    }

    trimmed
        .replace("\r\n", "\n")
        .split("\n\n")
        .filter_map(|event| {
            let data: Vec<&str> = event
                .lines()
                .filter_map(|line| line.strip_prefix("data:"))
                .map(str::trim_start)
                .collect();

            serde_json::from_str::<Value>(&data.join("\n")).ok()
        })
        .collect()
}

/// SERVER asked for its tools with codehead's sign-in: the tool count.
pub(crate) fn probe(server: &Server) -> Result<usize, String> {
    let initialize = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18",
        "capabilities": {},
        "clientInfo": {"name": "codehead", "version": env!("CARGO_PKG_VERSION")},
    }});
    let (_, session) = exchange(server, &initialize.to_string(), None)?;
    let session = (!session.is_empty()).then_some(session);
    let initialized = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
    let _ = exchange(server, &initialized.to_string(), session.as_deref());
    let list = json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"});
    let (messages, _) = exchange(server, &list.to_string(), session.as_deref())?;
    let reply = messages
        .iter()
        .find(|message| message["id"] == 2)
        .ok_or("tools/list: 0 JSON-RPC reply")?;
    if let Some(error) = reply.get("error") {
        return Err(format!("tools/list: {}", error["message"].as_str().unwrap_or("error")));
    }

    Ok(reply["result"]["tools"].as_array().map_or(0, Vec::len))
}

#[cfg(test)]
#[path = "mcp_bridge_tests.rs"]
mod tests;
