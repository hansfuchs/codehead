//! Credentials never enter the box: its agents' `git push`, `git fetch`, `gh pr …` come back
//! here over a reverse socket (`<run>/<id>.up` on both ends, ssh `-R`) and run with the owner's
//! keys in the local worktree, after the same checks as a local sandbox's calls
//! (`engine::remote_calls`). Ops (1 JSON line, 1 reply line):
//! - `push` {args, agent}: the box's commits into the local branch (`code::mirror`), then the
//!   push here.
//! - `sync` {remote}: `git fetch REMOTE` here, its refs into the box's clone: the box's own
//!   `git fetch` / `pull` read them from there.
//! - `gh` {args, cwd, agent}: gh here.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

use crate::engine::remote_calls::Call;

/// What the local side of a thread's upstream needs.
pub(crate) struct Local {
    pub id: String,
    pub remote: super::Remote,
    pub worktree: PathBuf,
    /// The box's worktree into the local one now (a push needs the box's commits here).
    pub mirror: Box<dyn Fn() -> Result<(), String> + Send + Sync>,
}

/// Serves the upstream of LOCAL at its socket until the process ends.
pub(crate) fn serve(local: Local) -> Result<(), String> {
    let path = super::upstream_socket(&local.id);
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let local = std::sync::Arc::new(local);

    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let local = local.clone();

            std::thread::spawn(move || serve_one(conn, &local));
        }
    });

    Ok(())
}

fn serve_one(conn: UnixStream, local: &Local) {
    let Ok(mut writer) = conn.try_clone() else { return };

    for line in BufReader::new(conn).lines().map_while(Result::ok) {
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(request) => handle(local, &request),
            Err(error) => json!({"ok": false, "error": format!("bad json: {error}")}),
        };

        if writeln!(writer, "{reply}").is_err() {
            return;
        }
    }
}

/// The reply to 1 upstream REQUEST.
pub(crate) fn handle(local: &Local, request: &Value) -> Value {
    let cwd = request["cwd"]
        .as_str()
        .and_then(|cwd| local.remote.local_path(Path::new(cwd), &local.worktree))
        .unwrap_or_else(|| local.worktree.clone());

    let call = |tool: &str, args: Value| {
        let local_request = json!({
            "tool": tool,
            "args": args,
            "cwd": cwd,
            "agent": request["agent"],
        });

        // a call the box's host asked the owner about came here checked: 0 2nd ask
        crate::engine::remote_calls::run(&local.id, &local_request, &|_, _| false)
    };

    match request["op"].as_str().unwrap_or_default() {
        "push" => match (local.mirror)() {
            Ok(()) => call("git", request["args"].clone()),
            Err(error) => {
                json!({"ok": false, "error": format!("the box's commits did not reach this machine: {error}")})
            }
        },
        "sync" => sync(local, request["remote"].as_str().unwrap_or("origin"), &call),
        "gh" => call("gh", request["args"].clone()),
        other => json!({"ok": false, "error": format!("upstream: unknown op {other:?}")}),
    }
}

fn sync(local: &Local, remote: &str, call: &dyn Fn(&str, Value) -> Value) -> Value {
    let fetched = call("git", json!(["fetch", "--quiet", remote]));

    if fetched["code"].as_i64() != Some(0) {
        return fetched;
    }

    match super::code::push_forge_refs(&local.worktree, &super::code::BoxClone::of(&local.remote), remote) {
        Ok(()) => json!({"ok": true}),
        Err(error) => json!({"ok": false, "error": error}),
    }
}

/// On the box: CALL of thread ID's agent, when it needs the owner's keys, through the relay.
/// None: it runs on the box (a `git config`, or the box's own fetch after a sync).
pub(crate) fn forward_call(id: &str, call: &Call) -> Option<Value> {
    let sub = call.args.first().map_or("", String::as_str);
    let args = json!(call.args);

    let request = match (call.tool.as_str(), sub) {
        ("git", "push") => json!({"op": "push", "args": args, "agent": call.agent, "cwd": call.cwd}),
        ("git", "fetch" | "pull" | "ls-remote") => {
            let reply = send(id, &json!({"op": "sync", "remote": remote_name(&call.args)}));

            // synced: the box's git reads the clone's copy of the forge refs
            return (reply["ok"].as_bool() != Some(true)).then_some(reply);
        }
        ("gh", _) => json!({"op": "gh", "args": args, "agent": call.agent, "cwd": call.cwd}),
        _ => return None,
    };

    Some(send(id, &request))
}

/// The remote a fetch / pull / ls-remote of ARGS names: its 1st word after the subcommand that
/// is not an option, else `origin`.
pub(crate) fn remote_name(args: &[String]) -> String {
    args.iter()
        .skip(1)
        .find(|arg| !arg.starts_with('-'))
        .cloned()
        .unwrap_or_else(|| "origin".into())
}

/// REQUEST to the relay of thread ID (the box's end of the upstream socket).
fn send(id: &str, request: &Value) -> Value {
    let path = super::upstream_socket(id);

    let reply = UnixStream::connect(&path)
        .map_err(|error| format!("0 relay on this box's upstream ({}): {error}", path.display()))
        .and_then(|mut stream| {
            stream.set_read_timeout(Some(Duration::from_mins(15))).ok();
            writeln!(stream, "{request}").map_err(|error| error.to_string())?;

            let mut line = String::new();

            BufReader::new(&stream)
                .read_line(&mut line)
                .map_err(|error| error.to_string())?;
            serde_json::from_str::<Value>(&line).map_err(|error| format!("relay reply: {error}"))
        });

    reply.unwrap_or_else(|error| json!({"ok": false, "error": error}))
}
