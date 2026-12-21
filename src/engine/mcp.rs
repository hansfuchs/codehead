//! `codehead mcp`: the MCP server (stdio, JSON-RPC 2.0) every agent session gets. Its tools
//! message the thread's host. $`CODEHEAD_THREAD`, $`CODEHEAD_AGENT`: the thread, the agent.

use std::fmt::Write as _;
use std::io::{BufRead, Write};

use serde_json::{Value, json};

use super::client;

/// The tool schemas. Every session gets the same list, always: a
/// changed tool list re-writes the harness's whole prompt cache (logs: 12 of 41 sessions
/// changed theirs, each a re-write of 100k+ tokens), all tools cost about 2k cached tokens.
fn tools() -> Value {
    serde_json::from_str(include_str!("mcp_tools.json")).expect("valid MCP tool definitions")
}

/// The names of codehead's MCP tools.
pub(crate) fn tool_names() -> Vec<String> {
    tools()
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|tool| tool["name"].as_str().map(String::from))
        .collect()
}

/// Bytes of the tool schemas (minified JSON, as harnesses pass them on).
pub(crate) fn schema_bytes() -> usize {
    tools().to_string().len()
}

fn file_done(thread: &str, agent: &str, args: &Value) -> Result<String, String> {
    let done = json!({"op": "file_done", "agent": agent, "file": args["file"]});

    client::send(thread, &done).map(|_| "the owner can type in it again".into())
}

/// Tool NAME with ARGS of AGENT on THREAD. Inside the sandbox the ops that write codehead's
/// records (read only there) run in the thread's host (`tool` command).
pub(crate) fn call(thread: &str, agent: &str, name: &str, args: &Value) -> Result<String, String> {
    let op = args["op"].as_str().unwrap_or_default();

    if crate::infra::shim_forward::sandboxed() && writes_records(name, op) {
        let reply = client::send(
            thread,
            &json!({"op": "tool", "agent": agent, "name": name, "args": args}),
        )?;

        return Ok(reply["text"].as_str().unwrap_or_default().to_string());
    }

    match (name, op) {
        ("send", _) => send_message(thread, agent, args),
        ("agents", _) => Ok(list_thread_agents(thread, agent)),
        ("thread", "status") => set_agent_status(thread, agent, args),
        ("thread", "title") => crate::domain::naming::set_title(
            thread,
            args["title"].as_str().unwrap_or_default(),
            args["branch"].as_str(),
        ),
        ("thread", "checks" | "bench") => confirm_commands(thread, op, args),
        ("thread_read", _) if args["search"].as_str().is_some_and(|query| !query.trim().is_empty()) => {
            crate::domain::lineage::search(thread, args["search"].as_str().unwrap_or_default())
        }
        ("thread_read", _) => crate::domain::lineage::read(
            thread,
            args["id"].as_str(),
            args["question"].as_str().unwrap_or_default(),
        ),
        ("file_done", _) => file_done(thread, agent, args),
        ("workers", _) => run_workers(thread, args),
        ("thread_create", _) => super::thread_create::create(thread, agent, args),
        ("repo_map", _) => {
            let dir = super::store::load(thread)
                .map(|loaded| loaded.work_dir())
                .ok_or("0 thread")?;
            let budget = args["budget"]
                .as_u64()
                .map_or(crate::domain::repo_map::BUDGET, |budget| budget as usize);

            crate::domain::repo_map::build(&dir, budget, crate::domain::repo_map::CTAGS_MAX)
        }
        ("review", "comment") => add_review_comments(thread, agent, args),
        ("review", "list") => Ok(list_review_comments(thread, args)),
        ("review", "resolve") => set_review_comment_status(thread, agent, args),
        ("review", "reply") => reply_to_review_comment(thread, agent, args),
        // `flow`: the tool's name before the rename, kept for older prompts and sessions. It takes
        // the old args only; new args (verdict, findings) exist on `sequence` alone.
        ("sequence" | "flow", "step") => advance_sequence(thread, agent, args),
        ("sequence" | "flow", "suggest") => suggest_sequence(thread, agent, args),
        ("stash", "name") => crate::domain::changes::stash::set_name(
            thread,
            args["id"].as_str().unwrap_or_default(),
            args["name"].as_str().unwrap_or_default(),
        ),
        ("stash", "restored") => {
            crate::domain::changes::stash::restored(thread, args["id"].as_str().unwrap_or_default())
        }
        ("thread" | "review" | "sequence" | "flow" | "stash", _) => Err(format!("{name}: unknown op `{op}`")),
        _ => Err(format!("unknown tool {name}")),
    }
}

/// Tool NAME's op OP writes codehead's records (titles, checks, comments, stashes).
/// The `thread` ops `checks` and `bench`: the lead confirms the repo's commands into
/// `.codehead/checks.toml` / `bench.toml` of the thread's worktree.
fn confirm_commands(thread: &str, op: &str, args: &Value) -> Result<String, String> {
    let dir = super::store::load(thread)
        .map(|loaded| loaded.work_dir())
        .ok_or("0 thread")?;

    if op == "bench" {
        crate::engine::bench::confirm(&dir, args)
    } else {
        crate::engine::checks::confirm(&dir, args)
    }
}

pub(crate) fn writes_records(name: &str, op: &str) -> bool {
    matches!(
        (name, op),
        ("thread", "title" | "checks" | "bench")
            | ("stash" | "thread_create", _)
            | ("review", "comment" | "resolve" | "reply")
    )
}

/// The `sequence` op step reply for the agent: the next step's text, a handoff, a wait, the end.
fn sequence_reply(result: &Value) -> String {
    if let Some(next) = result["text"].as_str() {
        return format!("Step done. Your next step:\n\n{next}");
    }

    if let Some(check) = result["checking"].as_str() {
        return format!(
            "codehead runs this step's check now (`{check}`). End your turn: the result comes as your next message (pass: the next step; fail: the failures)."
        );
    }

    if let Some(handed) = result["handed"].as_str() {
        return format!(
            "Step done. The next step went to @{handed}. End your turn; codehead brings the sequence back to you."
        );
    }

    match result["wait"].as_str() {
        Some("owner") => "Step done. The sequence waits for the owner's decision. End your turn and wait.".into(),
        Some("role") => "Step done. The next step's role has 0 agent: the owner picks one. End your turn.".into(),
        _ if result["finished"].as_bool() == Some(true) => "Step done. The sequence finished.".into(),
        _ => "Step done.".into(),
    }
}

fn handle(thread: &str, agent: &str, req: &Value) -> Option<Value> {
    let id = req.get("id")?.clone();

    let result = match req["method"].as_str().unwrap_or_default() {
        "initialize" => json!({
            "protocolVersion": req["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "codehead", "version": crate::infra::update::VERSION},
        }),
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => {
            let params = &req["params"];

            match call(
                thread,
                agent,
                params["name"].as_str().unwrap_or_default(),
                &params["arguments"],
            ) {
                Ok(text) => json!({"content": [{"type": "text", "text": text}]}),
                Err(error) => json!({"content": [{"type": "text", "text": error}], "isError": true}),
            }
        }
        method => {
            return Some(
                json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("method {method} not found")}}),
            );
        }
    };

    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

pub(crate) fn run() -> ! {
    let thread = std::env::var("CODEHEAD_THREAD").unwrap_or_default();
    let agent = std::env::var("CODEHEAD_AGENT").unwrap_or_default();
    let mut out = std::io::stdout().lock();

    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let Ok(req) = serde_json::from_str::<Value>(&line) else {
            continue;
        };

        // a notification (0 id) gets 0 reply
        if let Some(result) = handle(&thread, &agent, &req)
            && writeln!(out, "{result}").and_then(|()| out.flush()).is_err()
        {
            break;
        }
    }

    std::process::exit(0)
}

#[cfg(test)]
#[path = "mcp_tests.rs"]
mod tests;

/// The subject is the first line of the message: the agent reads it, the chat shows it.
fn with_subject(args: &Value) -> Value {
    let (Some(subject), Some(message)) = (args["subject"].as_str(), args["message"].as_str()) else {
        return args["message"].clone();
    };
    if subject.trim().is_empty() || message.trim_start().starts_with(subject.trim()) {
        return message.into();
    }

    format!("{}\n\n{message}", subject.trim()).into()
}

fn send_message(thread: &str, agent: &str, args: &Value) -> Result<String, String> {
    let text = with_subject(args);
    let reply = client::send(
        thread,
        &json!({"op": "send", "from": agent, "to": args["to"], "text": text}),
    )?;

    Ok(format!(
        "sent to {}",
        reply["to"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", ")
    ))
}
fn set_agent_status(thread: &str, agent: &str, args: &Value) -> Result<String, String> {
    let reply = client::send(
        thread,
        &json!({"op": "status", "agent": agent, "state": args["state"], "note": args["note"]}),
    )?;
    let unverified: Vec<&str> = reply["unverified"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if unverified.is_empty() {
        return Ok("status set".into());
    }

    Ok(format!(
        "status set, marked not verified: {}. codehead runs the checks itself; fix a red one, or say in your reply why it stays red.",
        unverified.join(", ")
    ))
}
fn run_workers(thread: &str, args: &Value) -> Result<String, String> {
    let dir = super::store::load(thread)
        .map(|loaded| loaded.work_dir())
        .ok_or("0 thread")?;

    crate::domain::workers::run_all(thread, &dir, &args["briefs"])
}
fn add_review_comments(thread: &str, agent: &str, args: &Value) -> Result<String, String> {
    let root = super::store::load(thread).map(|loaded| loaded.work_dir());
    let (kept, dropped) = quoted_comments(root.as_deref(), &args["comments"]);
    let ids = crate::domain::changes::agent_comments(thread, agent, root.as_deref(), &kept)?;
    let mut reply = format!(
        "{} comments added to the changes view (open): {}",
        ids.len(),
        ids.join(", ")
    );

    if !dropped.is_empty() {
        let _ = write!(
            reply,
            "\n{} dropped, the quote is not at the line (read the file again): {}",
            dropped.len(),
            dropped.join(", ")
        );
    }

    Ok(reply)
}

/// COMMENTS whose `quote` stands at their `file:line` in ROOT (`workers::quote_holds`), or
/// that carry 0 quote; the dropped ones as `file:line`. A finding on a line it never read is a
/// guess: the owner reads it as a fact.
pub(crate) fn quoted_comments(root: Option<&std::path::Path>, comments: &Value) -> (Value, Vec<String>) {
    // 0 array: `agent_comments` says what it needs
    if !comments.is_array() {
        return (comments.clone(), Vec::new());
    }

    let mut kept = Vec::new();
    let mut dropped = Vec::new();

    for comment in comments.as_array().into_iter().flatten() {
        let at = format!("{}:{}", comment["file"].as_str().unwrap_or_default(), comment["line"]);
        let quote = comment["quote"].as_str().filter(|quote| !quote.trim().is_empty());

        let holds = match (root, quote) {
            (Some(root), Some(quote)) => crate::domain::workers::quote_holds(root, &at, quote) == Some(true),
            _ => true,
        };

        if holds {
            kept.push(comment.clone());
        } else {
            dropped.push(at);
        }
    }

    (Value::Array(kept), dropped)
}
fn list_review_comments(thread: &str, args: &Value) -> std::string::String {
    // comments on files with 0 uncommitted changes: resolved first
    if let Some(loaded) = super::store::load(thread) {
        crate::domain::changes::settle_comments(thread, &loaded.work_dir());
    }

    crate::domain::changes::list_comments(thread, args["state"].as_str().unwrap_or("open"))
}
fn set_review_comment_status(thread: &str, agent: &str, args: &Value) -> Result<String, String> {
    let ids: Vec<String> = args["ids"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect();
    if ids.is_empty() {
        return Err("ids: 1 comment id or more (op list lists them)".into());
    }

    crate::domain::changes::set_comment_state(
        thread,
        agent,
        &ids,
        args["state"].as_str().unwrap_or("resolved"),
        args["note"].as_str().unwrap_or_default(),
    )
}
fn reply_to_review_comment(thread: &str, agent: &str, args: &Value) -> Result<String, String> {
    let id = args["id"].as_str().unwrap_or_default();
    let text = args["text"].as_str().unwrap_or_default();
    let comment = crate::domain::changes::threads::reply(thread, agent, id, text, false)?;

    // `@name`: that agent gets the thread at once (as a message of this agent)
    let space = super::store::load(thread).and_then(|loaded| loaded.space);
    let names: Vec<String> = crate::engine::accounts::reachable(space.as_deref())
        .into_iter()
        .map(|member| member.name)
        .collect();
    let to = crate::domain::changes::threads::mentioned(text, &names, agent);
    if to.is_empty() {
        return Ok(format!("reply added to {id}"));
    }

    let message = format!(
        "on comment {id} `{}`: {}\n\n{}",
        comment.path,
        text.trim(),
        crate::domain::changes::threads::context(&comment)
    );

    client::send(thread, &json!({"op": "send", "from": agent, "to": to, "text": message}))?;

    Ok(format!("reply added to {id}, sent to {}", to.join(", ")))
}
fn advance_sequence(thread: &str, agent: &str, args: &Value) -> Result<String, String> {
    let reply = client::send(
        thread,
        &json!({"op": "flow_step", "agent": agent, "of": args["of"], "step": args["step"], "again": args["again"], "pass_gate": args["pass_gate"], "note": args["note"], "verdict": args["verdict"], "findings": args["findings"]}),
    )?;

    Ok(sequence_reply(&reply))
}
fn suggest_sequence(thread: &str, agent: &str, args: &Value) -> Result<String, String> {
    let sequence = args.get("sequence").unwrap_or(&args["flow"]);

    client::send(
        thread,
        &json!({"op": "flow_suggest", "agent": agent, "flow": sequence, "reason": args["reason"]}),
    )?;
    Ok("suggestion shown to the owner. Go on with the current step until the owner switches.".into())
}
fn list_thread_agents(thread: &str, agent: &str) -> std::string::String {
    let (on, space) = super::store::load(thread).map_or_default(|loaded| (loaded.agents, loaded.space));
    let rows: Vec<Value> = crate::engine::accounts::reachable(space.as_deref())
                .iter()
                .map(|member| json!({"name": member.name, "harness": super::harness::harness_label(member), "mode": member.mode, "on_thread": on.contains(&member.name), "you": member.name == agent}))
                .collect();

    serde_json::to_string_pretty(&rows).unwrap_or_default()
}
