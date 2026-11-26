//! `>` handoff: a new thread that goes on from this one with a compact handoff document instead
//! of the full history. The side model (`harness.claude.side`) writes the document from the
//! thread's log; codehead adds exact facts (branch, worktree, changed files). The new thread
//! keeps the worktree, branch, ports and agents, starts fresh sessions, and opens with the
//! document as its prompt draft: the owner edits it, adds the next goal, sends.

use std::fmt::Write as _;
use std::process::{Command, Stdio};

use crate::engine::store::{self, Kind, Thread};

/// Transcript chars sent to the model (the latest kept).
const TRANSCRIPT_MAX: usize = 80_000;

/// 1 short line of tool call NAME with INPUT: `Edit src/x.rs`, `Bash cargo test`.
pub(crate) fn tool_line(name: &str, input: &serde_json::Value) -> String {
    let arg = ["file_path", "path", "command", "pattern", "url", "query", "description"]
        .iter()
        .find_map(|key| input[*key].as_str())
        .unwrap_or_default();
    let arg: String = arg.lines().next().unwrap_or_default().chars().take(120).collect();

    format!("{name} {arg}").trim().to_string()
}

/// The thread's log as plain text: messages in full, tool calls as 1 line each.
pub(crate) fn transcript(id: &str) -> String {
    transcript_since(id, 0, TRANSCRIPT_MAX, 0)
}

/// The log of thread ID from SINCE (unix ms) on, max. MAX chars (the latest kept). OUTPUTS:
/// chars kept of each successful tool output (0: none).
pub(crate) fn transcript_since(id: &str, since: u64, max: usize, outputs: usize) -> String {
    let mut out = String::new();

    for event in store::events(id).into_iter().filter(|event| event.ts >= since) {
        let who = event.agent.clone().unwrap_or_else(|| "owner".into());

        let line = match &event.kind {
            Kind::Prompt { from, to, text } => format!("\n### {from} → {}\n{text}\n", to.join(", ")),
            Kind::Text { text } => format!("\n### {who}\n{text}\n"),
            Kind::Tool { name, input, .. } => format!("- {who} ran: {}\n", tool_line(name, input)),
            Kind::ToolResult { ok: false, output, .. } => {
                format!("  failed: {}\n", output.lines().next().unwrap_or_default())
            }
            Kind::ToolResult { output, .. } if outputs > 0 && !output.trim().is_empty() => {
                output_lines(output, outputs)
            }
            Kind::Status { state, note } => format!("- {who} status: {state} · {note}\n"),
            Kind::Error { message } => format!("- {who} error: {message}\n"),
            Kind::Answer { label, allow, .. } => {
                format!("- owner answered: {label}{}\n", if *allow { "" } else { " (declined)" })
            }
            _ => continue,
        };

        out.push_str(&line);
    }

    if out.len() > max {
        let cut = out.len() - max;
        let cut = (cut..out.len()).find(|&i| out.is_char_boundary(i)).unwrap_or(0);

        out = format!("[… older part cut]\n{}", &out[cut..]);
    }

    out
}

/// A successful tool OUTPUT, its 1st MAX chars, indented under its call.
fn output_lines(output: &str, max: usize) -> String {
    let mut kept: String = output.trim().chars().take(max).collect();

    if kept.len() < output.trim().len() {
        kept.push_str(" …");
    }

    format!("  output:\n    {}\n", kept.replace('\n', "\n    "))
}

/// What codehead knows exactly about thread T: branch, worktree, ports, changed files.
pub(crate) fn facts(thread: &Thread) -> String {
    let dir = thread.work_dir();
    let git = |args: &[&str]| crate::domain::threads::git(&dir, args).1;
    let mut text = String::from("## Facts (from codehead)\n\n");

    let _ = writeln!(
        text,
        "- previous thread: {} ({}): ask its log with `thread_read`",
        thread.id,
        thread.title.lines().next().unwrap_or_default()
    );
    let _ = writeln!(text, "- directory: {}", dir.display());

    if let Some(branch) = &thread.branch {
        let _ = writeln!(text, "- branch: {branch}");
    }

    if let Some(port) = thread.port {
        let _ = writeln!(
            text,
            "- ports: {port}-{}",
            port + crate::infra::worktree_setup::PORTS - 1
        );
    }

    let status = git(&["status", "--short"]);

    if !status.trim().is_empty() {
        text.push_str("- uncommitted:\n");

        for line in status.lines().take(40) {
            let _ = writeln!(text, "  - `{}`", line.trim());
        }
    }

    append_files_touched(&mut text, &thread.id);
    append_open_comments(&mut text, &thread.id);
    let log = git(&["log", "--oneline", "-10"]);

    if !log.trim().is_empty() {
        text.push_str("- last commits:\n");

        for commit in log.lines() {
            let _ = writeln!(text, "  - {commit}");
        }
    }

    text
}

/// Tools whose `file_path` / `path` input is a file the agent wrote.
const WRITE_TOOLS: [&str; 5] = ["Edit", "Write", "MultiEdit", "NotebookEdit", "edit"];

/// The files the agents of thread ID wrote, 1st write first: the file trail every summary loses
/// first (Factory 2025), exact from the log.
fn append_files_touched(text: &mut String, id: &str) {
    let mut files: Vec<String> = Vec::new();

    for event in store::events(id) {
        let Kind::Tool { name, input, .. } = &event.kind else {
            continue;
        };

        let path = input["file_path"].as_str().or_else(|| input["path"].as_str());

        if let Some(path) = path.filter(|_| WRITE_TOOLS.contains(&name.as_str()))
            && !files.iter().any(|file| file == path)
        {
            files.push(path.to_string());
        }
    }

    if files.is_empty() {
        return;
    }

    text.push_str("- files the agents wrote:\n");

    for file in files.iter().take(60) {
        let _ = writeln!(text, "  - `{file}`");
    }
}

/// The thread's open review comments (`start` carries them into the new thread).
fn append_open_comments(text: &mut String, id: &str) {
    let comments = crate::domain::changes::read_comments(id);
    let open: Vec<_> = comments.iter().filter(|comment| comment.open()).collect();

    if open.is_empty() {
        return;
    }

    text.push_str("- open review comments:\n");

    for comment in open.iter().take(30) {
        let line = comment.text.lines().next().unwrap_or_default();

        let _ = writeln!(text, "  - {} `{}:{}`: {line}", comment.id, comment.path, comment.line);
    }
}

/// The prompt for the model: the template, the task, the transcript.
pub(crate) fn prompt(thread: &Thread, transcript: &str) -> String {
    format!(
        "Write the handoff document for a new thread that continues this one. The reader is a coding agent with 0 memory of this thread: give it everything it needs, nothing else.\n\
Sections, in this order, as Markdown `##` headings:\n\
## Goal — what the work is for, the owner's words where they matter.\n\
## Decisions — each with why.\n\
## State of the code — what is done and works, what is half done, what is broken; name files.\n\
## Failed approaches — what was tried and why it failed (do not retry).\n\
## Open todos — in order.\n\
## How to run and test — exact commands.\n\
## Owner preferences — how the owner wants things done, seen in this thread.\n\
Max. 350 words. The reader asks this thread's log for more with its tool `thread_read`: keep what it needs to start; leave out history, detail and reasons it can ask for. Facts only, no filler. Output only the document.\n\n\
# Task of the thread\n\n{}\n\n# Thread log\n{transcript}",
        thread.task
    )
}

/// The handoff document of thread ID by MODEL (blocking: run it on a thread).
pub(crate) fn write(id: &str, model: &str) -> Result<String, String> {
    let thread = store::load(id).ok_or_else(|| format!("no thread {id}"))?;
    let text = ask(
        &thread.work_dir(),
        model,
        "You write handoff documents between coding agents. Output only the document: 0 notes, 0 extra text.",
        &prompt(&thread, &transcript(id)),
    )?;

    // a trailing note paragraph of the model goes
    let doc: Vec<&str> = text
        .trim()
        .split("\n\n")
        .take_while(|paragraph| !paragraph.trim_start().starts_with("Note:"))
        .collect();

    Ok(format!(
        "# Handoff from \"{}\"\n\n{}\n\n{}",
        thread.title.lines().next().unwrap_or_default(),
        doc.join("\n\n").trim(),
        facts(&thread)
    ))
}

/// The answer of MODEL (`claude -p`, 0 tools, 0 settings) to PROMPT with SYSTEM, run in DIR
/// (blocking).
pub(crate) fn ask(dir: &std::path::Path, model: &str, system: &str, prompt: &str) -> Result<String, String> {
    let out = Command::new("claude")
        .current_dir(dir)
        .args([
            "-p",
            "--model",
            model,
            "--tools",
            "",
            "--strict-mcp-config",
            "--setting-sources",
            "",
            "--disable-slash-commands",
            "--no-session-persistence",
        ])
        .args(["--system-prompt", system])
        .args(["--output-format", "json"])
        .arg(prompt)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|error| format!("claude: {error}"))?;
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|error| format!("claude: {error}"))?;
    let text = value["result"].as_str().unwrap_or_default();

    if value["is_error"] == true || text.trim().is_empty() {
        return Err(text.lines().next().unwrap_or("0 answer").to_string());
    }

    Ok(text.to_string())
}

/// The file a view reads as its prompt draft once (then removes).
pub(crate) fn draft_path(id: &str) -> std::path::PathBuf {
    store::thread_dir(id).join("draft.md")
}

/// The new thread after OLD: same place, branch, ports, agents; fresh sessions; TASK its task,
/// 0 prompt draft yet.
fn create(old: &Thread, task: &str) -> Result<Thread, String> {
    let now = crate::engine::now_ms();
    let thread = Thread {
        id: crate::engine::new_id(),
        title: format!(
            "{} (cont.)",
            old.title
                .lines()
                .next()
                .unwrap_or_default()
                .trim_end_matches(" (cont.)")
        ),
        task: task.to_string(),
        created: now,
        updated: now,
        state: "open".into(),
        sessions: std::collections::BTreeMap::default(),
        carry: std::collections::BTreeMap::default(),
        fork: Vec::new(),
        setup: None,
        parent: Some(old.id.clone()),
        relation: Some(crate::domain::lineage::HANDOFF.into()),
        chain: Some(crate::domain::lineage::chain_of(old)),
        ..old.clone()
    };

    std::fs::create_dir_all(store::thread_dir(&thread.id)).map_err(|error| error.to_string())?;
    thread.save()?;
    carry_open_comments(&old.id, &thread.id);

    Ok(thread)
}

/// The open review comments of thread OLD go on in thread NEW (same worktree, same lines).
fn carry_open_comments(old: &str, new: &str) {
    let open: Vec<_> = crate::domain::changes::read_comments(old)
        .into_iter()
        .filter(crate::domain::changes::Comment::open)
        .collect();

    if !open.is_empty() {
        crate::domain::changes::write_comments(new, &open);
    }
}

/// Handoff documents on their way, per new thread: `None` while the model writes, the error
/// when it failed. In-process: a restart forgets them (the thread keeps its facts).
static WRITING: std::sync::Mutex<std::collections::BTreeMap<String, Option<String>>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

/// Where the document of new thread ID is.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Writing {
    /// 0 document on its way.
    Idle,
    /// The model writes it.
    Busy,
    /// The model failed (the error, once).
    Failed(String),
}

/// The new thread after OLD opens at once; the side model writes its document on a thread
/// (then its prompt draft and its task). MODEL: the side model.
pub(crate) fn start_writing(old: &Thread, model: String) -> Result<Thread, String> {
    let thread = create(old, "")?;
    let new = thread.id.clone();
    let old = old.id.clone();

    set_writing(&new, None);

    if cfg!(test) {
        return Ok(thread);
    }

    std::thread::spawn(move || {
        let done = write(&old, &model).and_then(|doc| finish(&new, &doc));

        match done {
            Ok(()) => forget(&new),
            Err(error) => set_writing(&new, Some(error)),
        }
    });

    Ok(thread)
}

/// The document DOC of new thread ID: its task, its prompt draft.
pub(crate) fn finish(id: &str, doc: &str) -> Result<(), String> {
    let mut thread = store::load(id).ok_or_else(|| "thread gone".to_string())?;

    thread.task = doc.to_string();
    thread.save()?;
    std::fs::write(draft_path(id), format!("{doc}\n\n## Next\n\n")).map_err(|error| error.to_string())
}

/// The state of the document of new thread ID (a failure: reported once).
pub(crate) fn writing(id: &str) -> Writing {
    let mut map = writing_map();

    match map.get(id) {
        None => Writing::Idle,
        Some(None) => Writing::Busy,
        Some(Some(_)) => map.remove(id).flatten().map_or(Writing::Idle, Writing::Failed),
    }
}

/// The document of new thread ID landed: 0 wait.
pub(crate) fn forget(id: &str) {
    writing_map().remove(id);
}

fn set_writing(id: &str, error: Option<String>) {
    writing_map().insert(id.to_string(), error);
}

fn writing_map() -> std::sync::MutexGuard<'static, std::collections::BTreeMap<String, Option<String>>> {
    WRITING.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A prompt draft of thread ID waiting for its view (read once).
pub(crate) fn take_draft(id: &str) -> Option<String> {
    let path = draft_path(id);
    let draft = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);

    Some(draft)
}

#[cfg(test)]
#[path = "handoff_tests.rs"]
mod tests;
