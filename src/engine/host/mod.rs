//! `codehead host <thread>`: the detached process that owns a thread. It keeps 1 harness session
//! per working agent, writes every event to the thread's log, and takes commands on a Unix socket
//! (`<data>/run/<thread>.sock`, 1 JSON object per line, 1 reply line each). Each request carries
//! a `token` (`engine::auth`): the owner's key, or an agent's token (only the agent ops).
//!
//! Commands (`op`):
//! - `prompt` {text, to?}: an owner message. TO, else the @names in TEXT, else the lead.
//! - `send` {from, to, text}: an agent's message (the `send` tool).
//! - `answer` {id, allow, answers?, option?, label}: the owner's pick for an open ask
//!   (OPTION: an ACP agent's option id).
//! - `interrupt`: stop the running turns.
//! - `join` {agent, text?}, `leave` {agent}: thread members.
//! - `status` {agent, state, note}: the `set_status` tool.
//! - `file_done` {agent, file}: the tool of that name.
//! - `reload` {agent, fresh?}: end the agent's idle session (its profile changed).
//! - `compact` `{agents?, min_share?}`: compact the idle agents' contexts (`min_share`: only
//!   those at that context share (%) or more).
//! - `move` {repo, branch}: move the thread to a new worktree of REPO on BRANCH (the edit
//!   form); refused while an agent is mid-turn.
//! - `ping`: live / busy agents, open asks.
//! - `subscribe`: the connection stays open; the host writes 1 JSON line per push: `live`
//!   {agent, text} (the live text so far, once), `delta` {agent, text} (a token chunk), `wake`
//!   (new log lines).
//! - `stop`: end every session, exit.
//! - `git` {args}: a read of git in the thread's work dir (`remote::host_git`): a remote
//!   thread's changes view reads the box's worktree with it.
//!
//! Sessions start on the first message to their agent and resume the agent's last harness
//! session. 15 min. without a turn, an open ask or a command: the host exits (sessions resume
//! on the next message).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::ops::ControlFlow;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::roster;
use crate::engine::harness::{self, Out, Session};
use crate::engine::store::{self, Event, Kind};

/// The host's idle end. The harness's prompt cache outlives it: a resumed session sends the same
/// prefix (the system prompt holds 0 per-turn text), and Claude Code's cache lives 1 h. Logs of
/// 102 turns: a turn after a 15-60 min gap wrote a median 22k cache tokens (< 4 min: 14k), after
/// 60+ min 139k. A warm session would save 0 tokens here.
const IDLE: Duration = Duration::from_mins(15);
/// Error of a turn the owner interrupted (the stream shows it as a note, not an error).
pub(crate) const INTERRUPTED: &str = "interrupted";

pub(crate) fn socket(id: &str) -> PathBuf {
    super::run_dir().join(format!("{id}.sock"))
}

enum Input {
    Cmd(Value, Sender<Value>),
    /// A view subscribed: lines for it (`wake`, `delta`) go to this sender.
    Subscribe(Sender<String>),
    Harness(String, Out),
    /// The worktree setup ended: its label, ok, output.
    Setup(String, bool, String),
    /// The pull of main before the 1st turn ended: ok, its last line.
    Pull(bool, String),
    /// The new thread's worktree: (its path, its port) or the error.
    Worktree(Result<(PathBuf, u16), String>),
    /// A sandboxed agent's call that runs only after the owner's yes.
    Gate(Gate),
    /// A flow step's check ended (`flow_checks`).
    Check(flow_checks::FlowCheck),
    /// An agent's wait for files it wants to change ended (`edit_claims`).
    Claimed(edit_claims::Claimed),
}

/// A call of a sandboxed agent that waits for the owner (`remote_calls`): who, what, why, where
/// the answer goes.
pub(crate) struct Gate {
    agent: String,
    command: String,
    why: String,
    answer: Sender<bool>,
}

struct Live {
    session: Session,
    busy: bool,
    /// The owner interrupted the running turn: its end is no error.
    interrupted: bool,
    /// The agent's MCP servers at the session's start (`servers::stamp`): another stamp at the
    /// next message → a new process (resumed) with the new set.
    mcp: String,
    /// The thread's sandbox access at the session's start (`access_stamp`): the owner changed
    /// it → a new process (resumed) in the new sandbox at the next message.
    access: String,
    /// The usage key of the login it runs (`claude@work`): its limits and $ go there; another
    /// in the roster → a new process at the next message.
    login: String,
    /// When its account was signed in (`accounts::stamp`): a new token → a new process at the
    /// next message.
    signed: u64,
    /// When the host saw the harness process gone (`reap_exited`): its stdout can stay open.
    exited: Option<Instant>,
}

struct Host {
    id: String,
    /// The codehead binary of the host's build (`engine::build`): its agents' MCP servers,
    /// shims and proxy bridge run it.
    exe: PathBuf,
    /// The build the host runs, the last look for a newer one (`poll_host`: idle on an older
    /// build, the host ends; the next message starts it on the newest).
    build: Option<String>,
    build_checked: Instant,
    sessions: HashMap<String, Live>,
    /// Open asks: request id → (agent, request).
    asks: HashMap<String, (String, Value)>,
    /// Asks of sandboxed agents' calls (`Gate`): ask id → where the owner's answer goes.
    gates: HashMap<String, Sender<bool>>,
    harness_tx: Sender<(String, Out)>,
    last: Instant,
    /// `stop` came: exit after its reply.
    stopping: bool,
    /// Open views (`subscribe`): each gets `wake` per log line and the live text chunks.
    subs: std::cell::RefCell<Vec<Sender<String>>>,
    /// Per agent: live text since its last logged message: a new subscriber gets it first.
    live: HashMap<String, String>,
    /// Per agent in a turn: its tokens so far (`ping` gives them to the cost box).
    turn_use: HashMap<String, crate::engine::harness::TurnUse>,
    /// The worktree setup (or the pull of main) runs: messages wait in QUEUE (agent, text)
    /// until it ends.
    setup_running: bool,
    queue: Vec<(String, String)>,
    /// Messages of the last command (agent, text): delivered after its reply. A harness start
    /// and the edits snapshot take a second in a big repo; the sender never waits for them.
    later: Vec<(String, String)>,
    /// Subagents of the agents (their start, steps, end into the log).
    subagents: crate::engine::subagents::Tracker,
    sub_scan: Instant,
    /// Agents stopped on a usage limit: when each gets `continue` (unix ms; thread.json keeps it).
    resume: HashMap<String, u64>,
    /// The model each agent's session logged last: a switch (ACP) logs the session again.
    models: HashMap<String, String>,
    /// Messages to this thread's agents while a sub-thread of it runs (same checkout): they go
    /// at its `sub_done`.
    held: Vec<(String, String)>,
    /// This thread as a sub-thread: its end.
    kid: Kid,
    /// The last look at this thread's running sub-threads (`kids_check`).
    kids_at: Instant,
    /// Per agent: the thread facts it got last (`harness::thread_facts`): new ones go with its
    /// next message.
    told: HashMap<String, String>,
    /// What the running turns may change for later (`sessions::note_watch`).
    watch: std::cell::RefCell<Watch>,
    /// Per agent: its last tool call and how often in a row (`events::note_repeat`).
    repeats: HashMap<String, (String, u32)>,
    /// Paths the sandbox blocked for an agent, told to the owner once each (`sandbox_hint`).
    blocked: std::collections::HashSet<String>,
    /// The host loop's own inputs: background work (a step's check) reports back here.
    inputs: Option<Sender<Input>>,
    /// The agents' files that the code tab of every window locks.
    claims: std::cell::RefCell<edit_claims::EditClaims>,
}

/// What the host notes when the running turns started, to name at their end what changed.
#[derive(Default)]
struct Watch {
    /// the repo's branches, tags and replace refs (`ref_guard`)
    refs: Option<crate::engine::ref_guard::Refs>,
    /// the thread's own branches at the turn start (a later `symbolic-ref` changes 0)
    own: Vec<String>,
    /// what runs as the owner later (`later_guard`)
    later: Option<crate::engine::later_guard::Marks>,
}

/// A sub-thread whose host is down this long after its start: lost.
const KID_LOST: u64 = 20_000;

/// A sub-thread's run: turns ended, the error that failed it, idle since (its end: idle a while
/// after 1+ turns).
#[derive(Default)]
struct Kid {
    turns: usize,
    failed: Option<String>,
    idle_at: Option<Instant>,
}

/// A sub-thread idle this long after its last turn: done (an agent's `send` starts the next
/// turn within it).
const KID_DONE: Duration = Duration::from_secs(3);

/// A sub-thread's result to its thread: at most this many chars.
const KID_TEXT: usize = 20_000;

/// The text an agent gets when its usage window reset.
pub(crate) const RESUME_TEXT: &str = "[codehead: your usage limit window reset. Continue the task where you stopped.]";

/// When a usage limit of error ERR on HARNESS ends (unix ms): its plan window at 100 % that
/// resets last, else the `resets 1:50pm` of ERR (local time, the next one), else 30 min; + 1 min.
pub(crate) fn resume_at(err: &str, now: u64, harness: &str) -> u64 {
    let harness = harness.split('/').next().unwrap_or_default();
    let full = crate::engine::limits::read()
        .into_iter()
        .filter(|window| window.harness == harness && window.pct >= 99.5)
        .filter_map(|window| window.resets)
        .map(|seconds| seconds * 1000)
        .filter(|&reset_ms| reset_ms > now)
        .max();

    let parsed = || {
        static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();

        let captures = RE
            .get_or_init(|| {
                regex::Regex::new(r"(?i)resets\s+(?:at\s+)?(\d{1,2})(?::(\d{2}))?\s*(am|pm)?").expect("valid regex")
            })
            .captures(err)?;

        let mut hour: i32 = captures[1].parse().ok()?;
        let minute: i32 = captures
            .get(2)
            .map_or(Some(0), |matched| matched.as_str().parse().ok())?;

        match captures.get(3).map(|meridiem| meridiem.as_str().to_ascii_lowercase()) {
            Some(meridiem) if meridiem == "pm" && hour < 12 => hour += 12,
            Some(meridiem) if meridiem == "am" && hour == 12 => hour = 0,
            _ => {}
        }

        let secs = (now / 1000) as libc::time_t;

        // SAFETY: localtime_r / mktime read and write only TM.
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };

        unsafe { libc::localtime_r(&raw const secs, &raw mut tm) };
        tm.tm_hour = hour;
        tm.tm_min = minute;
        tm.tm_sec = 0;
        let mut at = unsafe { libc::mktime(&raw mut tm) } as i64 * 1000;

        if at <= now as i64 {
            at += 86_400_000;
        }

        u64::try_from(at).ok()
    };

    full.or_else(parsed).unwrap_or(now + 30 * 60_000) + 60_000
}

/// @names in TEXT that name an active agent, in order, once each.
pub(crate) fn mentions(text: &str, names: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();

    for (i, _) in text.match_indices('@') {
        if i > 0
            && text[..i]
                .chars()
                .next_back()
                .is_some_and(|before| before.is_alphanumeric() || before == '`')
        {
            continue;
        }

        let word: String = text[i + 1..]
            .chars()
            .take_while(|character| character.is_ascii_alphanumeric() || *character == '-' || *character == '_')
            .collect();

        if let Some(name) = names.iter().find(|name| name.eq_ignore_ascii_case(&word))
            && !out.contains(name)
        {
            out.push(name.clone());
        }
    }

    out
}

// ---------- flows ----------

/// A flow move's result for the agent that reported (the `flow` tool's text, op step).
fn moved_reply(text: Option<&String>, handed: Option<&String>, wait: Option<&str>) -> Value {
    json!({"text": text, "handed": handed, "wait": wait})
}

/// The end of a turn whose session ended (stop, crash, exit): 0 cost known.
fn session_ended() -> Kind {
    Kind::TurnEnd {
        cost: 0.0,
        input: 0,
        output: 0,
        cache_read: 0,
        cache_write: 0,
        ctx: 0,
        window: 0,
        ms: 0,
        error: Some("session ended".into()),
    }
}

/// SIGTERM / SIGINT / SIGHUP came: the host loop ends its sessions and exits.
static SIGNALED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

extern "C" fn on_signal(_: libc::c_int) {
    SIGNALED.store(true, std::sync::atomic::Ordering::Relaxed);
}

fn catch_signals() {
    for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        // SAFETY: the handler only stores to an atomic (async-signal-safe).
        unsafe { libc::signal(signal, on_signal as *const () as libc::sighandler_t) };
    }
}

/// 1 connection to the host of thread ID.
fn serve(conn: UnixStream, tx: &Sender<Input>, id: &str) {
    let Ok(mut writer) = conn.try_clone() else { return };

    for line in BufReader::new(conn).lines().map_while(Result::ok) {
        let request = serde_json::from_str::<Value>(&line)
            .map_err(|error| format!("bad json: {error}"))
            .and_then(|request| {
                let role = crate::engine::auth::role(id, request["token"].as_str());

                crate::engine::auth::authorize(&role, request)
            });

        let reply = match request {
            // a view subscribes: this connection carries the host's lines from now on
            Ok(request) if request["op"] == "subscribe" => {
                serve_subscription(tx, &mut writer);
                return;
            }
            // a sandboxed agent's git push, gh pr …: here, outside the host loop (a push takes
            // seconds)
            Ok(request) if request["op"] == "remote" => {
                crate::engine::remote_calls::run(id, &request, &|call, why| owner_says_yes(tx, call, why))
            }
            // a message to an MCP server with codehead's OAuth sign-in: here, off the host loop (a
            // tool call takes seconds to minutes)
            Ok(request) if request["op"] == "mcp" => crate::engine::mcp_bridge::forward(&request),
            // a read of git in the thread's worktree (a remote thread's changes view): here, off
            // the host loop
            Ok(request) if request["op"] == "git" => match store::load(id) {
                Some(thread) => crate::engine::remote::host_git(&thread.work_dir(), &request),
                None => json!({"ok": false, "error": format!("thread {id} gone")}),
            },
            Ok(request) => match forward_command(tx, request) {
                Some(reply) => reply,
                None => return,
            },
            Err(error) => json!({"ok": false, "error": error}),
        };

        if writeln!(writer, "{reply}").is_err() {
            return;
        }
    }
}

/// CALL of a sandboxed agent as an ask in the thread (WHY on it): the owner's answer. 0 answer
/// (the ask went with the turn, the host stopped): no.
fn owner_says_yes(tx: &Sender<Input>, call: &crate::engine::remote_calls::Call, why: &str) -> bool {
    let (answer, answered) = mpsc::channel();
    let gate = Gate {
        agent: call.agent.clone(),
        command: call.command_line(),
        why: why.to_string(),
        answer,
    };

    tx.send(Input::Gate(gate)).is_ok() && answered.recv().unwrap_or(false)
}

fn forward_command(tx: &Sender<Input>, request: Value) -> Option<Value> {
    let (reply_tx, reply_rx) = mpsc::channel();
    if let ControlFlow::Break(()) = send_command_input(tx, request, reply_tx) {
        return None;
    }

    Some(
        reply_rx
            .recv()
            .unwrap_or_else(|_| json!({"ok": false, "error": "host stopped"})),
    )
}

fn send_command_input(tx: &Sender<Input>, request: Value, reply_tx: Sender<Value>) -> ControlFlow<()> {
    if tx.send(Input::Cmd(request, reply_tx)).is_err() {
        return ControlFlow::Break(());
    }

    ControlFlow::Continue(())
}

fn serve_subscription(tx: &Sender<Input>, writer: &mut UnixStream) {
    let (line_tx, line_rx) = mpsc::channel::<String>();
    if tx.send(Input::Subscribe(line_tx)).is_err() || writeln!(writer, "{}", json!({"ok": true})).is_err() {
        return;
    }

    for line in line_rx {
        if writeln!(writer, "{line}").is_err() {
            return;
        }
    }
}

/// Bind the socket of thread ID. Err: another host serves it (or the bind failed).
/// The lock file (held for the host's life) closes the race of 2 hosts started at once.
fn bind(id: &str) -> Result<(UnixListener, std::fs::File), String> {
    let path = socket(id);

    super::ensure_run_dir()?;
    let lock = super::lock(&super::run_dir().join(format!("{id}.lock")), false)
        .map_err(|_| "a host serves this thread".to_string())?;

    if UnixStream::connect(&path).is_ok() {
        return Err("a host serves this thread".into());
    }

    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).map_err(|error| format!("{}: {error}", path.display()))?;

    Ok((listener, lock))
}

/// Worktree WT stays on BRANCH (`crate::infra::branch_pin`); a failure: in the host's log.
fn pin_branch(worktree: &Path, branch: &str) {
    if let Err(error) = crate::infra::branch_pin::pin(worktree, branch) {
        eprintln!("codehead host: pin {} to {branch}: {error}", worktree.display());
    }
}

mod runtime;
pub(crate) use runtime::run;

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "host_resume_tests.rs"]
mod resume_tests;

mod sessions;

mod resume;

mod commands;

mod events;

mod setup;

mod flows;

mod edit_claims;
mod flow_checks;
mod flow_owner;

mod children;

mod compact;

mod thread_move;
