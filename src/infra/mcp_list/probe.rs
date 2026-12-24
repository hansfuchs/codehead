use super::{
    BufRead, BufReader, Command, Duration, INIT, INITIALIZED, Instant, LIST, Server, Status, Stdio, Value, Write,
    servers,
};
use crate::engine::mcp_bridge::{self, http};
use crate::infra::process::Detached;

/// Server S, asked for its tools: (state, tool count, error).
pub(crate) fn probe(server: &Server) -> Status {
    let at = crate::engine::now_ms();

    if server.oauth && !mcp_bridge::signed_in(server) {
        return Status {
            state: "needs-auth".into(),
            error: format!("not signed in: l, or `codehead mcp-login {}`", server.name),
            source: "codehead".into(),
            at,
            ..Default::default()
        };
    }

    let result = match server.kind.as_str() {
        _ if server.oauth => probe_http(|body, session| mcp_bridge::exchange(server, body, session)),
        "stdio" => probe_stdio(server),
        "http" => probe_http(|body, session| post(server, body, session)),
        // SSE: only a session tells
        _ => {
            return Status {
                state: "unknown".into(),
                source: "codehead".into(),
                at,
                ..Default::default()
            };
        }
    };

    match result {
        Ok(count) => Status {
            state: "connected".into(),
            tools: Some(count),
            source: "codehead".into(),
            at,
            ..Default::default()
        },
        Err(reason) if reason.contains("HTTP 401") || reason.to_lowercase().contains("unauthorized") => Status {
            state: "needs-auth".into(),
            error: "needs OAuth sign-in: codehead cannot sign in for a harness".into(),
            source: "codehead".into(),
            at,
            ..Default::default()
        },
        Err(reason) => Status {
            state: "failed".into(),
            error: reason,
            source: "codehead".into(),
            at,
            ..Default::default()
        },
    }
}

pub(super) fn probe_stdio(server: &Server) -> Result<usize, String> {
    let cmd = server.command.clone().unwrap_or_default();
    let mut command = Command::new(&cmd);

    command
        .args(&server.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .detached();

    for (key, value) in &server.env {
        command.env(key, servers::resolve(value)?);
    }

    let mut child = command.spawn().map_err(|error| format!("{cmd}: {error}"))?;
    let mut stdin = child.stdin.take().ok_or("0 stdin")?;
    let stdout = child.stdout.take().ok_or("0 stdout")?;
    let (tx, rx) = std::sync::mpsc::channel::<Value>();

    std::thread::spawn(move || {
        read_responses(stdout, &tx);
    });

    let deadline = Instant::now() + Duration::from_secs(20);

    let wait = |id| wait_reply(&rx, deadline, id);

    let tools = (|| {
        writeln!(stdin, "{INIT}").map_err(|error| error.to_string())?;
        wait(1)?;
        writeln!(stdin, "{INITIALIZED}\n{LIST}").map_err(|error| error.to_string())?;
        let reply = wait(2)?;

        Ok(reply["tools"].as_array().map_or(0, Vec::len))
    })();

    // `npx` starts the server as a child of its own: the whole group ends
    drop(stdin);
    crate::infra::process::end_group(&mut child, Duration::from_millis(500));

    tools
}

/// 1 POST to the server: its messages and its session id.
pub(super) fn post(server: &Server, body: &str, session: Option<&str>) -> Result<(Vec<Value>, String), String> {
    let mut headers = vec![
        "Content-Type: application/json".to_string(),
        "Accept: application/json, text/event-stream".to_string(),
    ];

    for (key, value) in &server.headers {
        headers.push(format!("{key}: {}", servers::resolve(value)?));
    }

    if let Some(id) = session {
        headers.push(format!("Mcp-Session-Id: {id}"));
    }

    let url = server.url.as_deref().unwrap_or_default();
    let reply = http::request("POST", url, &headers, Some(body), 20)?;
    if !reply.ok() {
        return Err(format!("HTTP {}", reply.status));
    }

    let session = reply.header("mcp-session-id").unwrap_or_default().to_string();

    Ok((mcp_bridge::messages_of(&reply.body), session))
}

/// The tool count of a server reached with ASK (message, session id → its messages, session id).
pub(super) fn probe_http(
    ask: impl Fn(&str, Option<&str>) -> Result<(Vec<Value>, String), String>,
) -> Result<usize, String> {
    let (messages, session) = ask(INIT, None)?;

    result_of("initialize", 1, &messages)?;

    let session = (!session.is_empty()).then_some(session);
    let _ = ask(INITIALIZED, session.as_deref());
    let (messages, _) = ask(LIST, session.as_deref())?;

    Ok(result_of("tools/list", 2, &messages)?["tools"]
        .as_array()
        .map_or(0, Vec::len))
}

/// The result of METHOD's reply (to request ID) in MESSAGES.
fn result_of(method: &str, id: u64, messages: &[Value]) -> Result<Value, String> {
    messages
        .iter()
        .find_map(|message| answer_to(id, message))
        .unwrap_or_else(|| Err("0 JSON-RPC reply".into()))
        .map_err(|error| format!("{method}: {error}"))
}

/// What MESSAGE answers to request ID; None: another message (a server's own request may carry the same id).
fn answer_to(id: u64, message: &Value) -> Option<Result<Value, String>> {
    if message["id"] != id || message.get("method").is_some() {
        return None;
    }

    Some(match message.get("error") {
        Some(error) => Err(error["message"].as_str().unwrap_or("error").to_string()),
        None => Ok(message["result"].clone()),
    })
}

/// Every codehead server probed (in parallel), the results recorded as harness `codehead`.
pub(crate) fn probe_all(list: &[Server]) -> Vec<(String, Status)> {
    let jobs: Vec<_> = list
        .iter()
        .cloned()
        .map(|server| std::thread::spawn(move || (server.name.clone(), probe(&server))))
        .collect();
    let rows: Vec<(String, Status)> = jobs.into_iter().filter_map(|j| j.join().ok()).collect();

    servers::record("codehead", rows.clone());
    rows
}

/// The JSON lines of STDOUT into TX (bytes: a non-UTF-8 line is skipped, never the end).
fn read_responses(stdout: std::process::ChildStdout, tx: &std::sync::mpsc::Sender<Value>) {
    let mut reader = BufReader::new(stdout);
    let mut line = Vec::new();

    loop {
        line.clear();

        if matches!(reader.read_until(b'\n', &mut line), Ok(0) | Err(_)) {
            return;
        }

        if let Ok(message) = serde_json::from_slice::<Value>(&line)
            && tx.send(message).is_err()
        {
            return;
        }
    }
}

fn wait_reply(rx: &std::sync::mpsc::Receiver<Value>, deadline: Instant, id: u64) -> Result<Value, String> {
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let message = rx.recv_timeout(left).map_err(|_| "0 answer in 20s".to_string())?;
        if let Some(answer) = answer_to(id, &message) {
            return answer;
        }
    }
}
