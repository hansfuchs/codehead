//! `codehead mcp-bridge <server>`: the stdio MCP server an agent's harness starts, in its
//! sandbox. Each JSON-RPC message goes to the thread's host (op `mcp`, `super::forward`); the
//! host's answers come out on stdout. Requests run in parallel (a harness sends several tool
//! calls at once); `initialize` and notifications in order. A session the server dropped (HTTP
//! 404): 1 new `initialize`, 1 more try.

use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

/// What every request thread shares.
#[derive(Clone)]
struct Link {
    thread: String,
    server: String,
    session: Arc<Mutex<String>>,
    /// The harness's `initialize`: sent again when the server drops the session.
    hello: Arc<Mutex<Option<Value>>>,
    out: Arc<Mutex<std::io::Stdout>>,
}

/// `codehead mcp-bridge <server>`.
pub(crate) fn main(server: &str) -> ! {
    let Ok(thread) = std::env::var("CODEHEAD_THREAD") else {
        crate::infra::terminal::fail("mcp-bridge: $CODEHEAD_THREAD not set (codehead starts this)", 2);
    };

    let link = Link {
        thread,
        server: server.to_string(),
        session: Arc::new(Mutex::new(String::new())),
        hello: Arc::new(Mutex::new(None)),
        out: Arc::new(Mutex::new(std::io::stdout())),
    };

    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };

        let request = message.get("id").is_some() && message["method"].is_string();

        if message["method"] == "initialize" {
            link.greet(&message);
        } else if request {
            let worker = link.clone();

            std::thread::spawn(move || worker.handle(&message));
        } else {
            link.handle(&message);
        }
    }

    std::process::exit(0)
}

impl Link {
    /// The harness's `initialize`: kept for a new session, then sent.
    fn greet(&self, message: &Value) {
        if let Ok(mut hello) = self.hello.lock() {
            *hello = Some(message.clone());
        }

        self.handle(message);
    }

    fn handle(&self, message: &Value) {
        let mut result = self.send(message);

        if result.as_ref().is_err_and(|error| error.contains("HTTP 404")) && self.reopen() {
            result = self.send(message);
        }

        match result {
            Ok(replies) => self.write(&replies),
            Err(error) if message.get("id").is_some() && message["method"].is_string() => {
                let reply = json!({"jsonrpc": "2.0", "id": message["id"], "error": {"code": -32000, "message": error}});

                self.write(&[reply]);
            }
            Err(error) => eprintln!("codehead mcp-bridge {}: {error}", self.server),
        }
    }

    /// MESSAGE through the host: the server's answers. The session id it names is kept.
    fn send(&self, message: &Value) -> Result<Vec<Value>, String> {
        let session = self.session.lock().map(|session| session.clone()).unwrap_or_default();
        let command = json!({"op": "mcp", "server": self.server, "message": message, "session": session});
        let wait = Duration::from_secs(super::CALL_SECONDS + 30);
        let reply = crate::engine::client::send_within(&self.thread, &command, wait)?;

        if let Some(id) = reply["session"].as_str().filter(|id| !id.is_empty())
            && let Ok(mut session) = self.session.lock()
        {
            id.clone_into(&mut session);
        }

        Ok(reply["messages"].as_array().cloned().unwrap_or_default())
    }

    /// A new session: the harness's `initialize` again (its answer dropped: the harness has one).
    fn reopen(&self) -> bool {
        let Some(hello) = self.hello.lock().ok().and_then(|hello| hello.clone()) else {
            return false;
        };

        if let Ok(mut session) = self.session.lock() {
            session.clear();
        }

        let initialized = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});

        self.send(&hello).is_ok() && self.send(&initialized).is_ok()
    }

    fn write(&self, messages: &[Value]) {
        let Ok(mut out) = self.out.lock() else { return };

        for message in messages {
            let _ = writeln!(out, "{message}");
        }

        let _ = out.flush();
    }
}
