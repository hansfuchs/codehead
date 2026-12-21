//! The kinds of a thread's events: 1 JSON object per line of `events.jsonl`, tagged `kind`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Kind {
    /// A message into the thread: FROM `owner` or an agent, TO the agents it went to.
    Prompt {
        from: String,
        to: Vec<String>,
        text: String,
    },
    /// Agent text, 1 block (markdown).
    Text {
        text: String,
    },
    /// An agent thought (a reasoning summary), 1 block. Empty thinking: 0 events.
    Thought {
        text: String,
    },
    /// A tool call of the agent.
    Tool {
        id: String,
        name: String,
        input: Value,
    },
    /// The result of tool call ID (OUTPUT cut: `cap_output`).
    ToolResult {
        id: String,
        ok: bool,
        output: String,
    },
    /// codehead's own checks after a turn: the start (RUNNING: their kinds) or the end (RUNS: the
    /// repo's commands and the red scanners; MOVED: a file changed while they ran). PID: the host.
    Checks {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        running: Vec<crate::engine::checks::Kind>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        runs: Vec<crate::engine::checks::Run>,
        #[serde(default, skip_serializing_if = "crate::domain::serialization::is_default")]
        moved: bool,
        #[serde(default)]
        pid: u32,
    },
    /// What codehead itself saw of a tool call, logged before its result.
    Effect(super::effect::Effect),
    /// The agent waits on the owner: a permission request or a question (`AskUserQuestion`).
    Ask {
        id: String,
        tool: String,
        input: Value,
    },
    /// The owner's answer to ask ID.
    Answer {
        id: String,
        allow: bool,
        label: String,
    },
    /// The agent started a turn.
    TurnStart,
    /// The host scans the owner's $HOME for the agent's sandbox before its spawn (0 scan on
    /// disk yet): the card shows `scanning…` until DONE.
    Scan {
        done: bool,
    },
    /// The agent ended a turn: its cost in USD, tokens, context size, error if any.
    TurnEnd {
        cost: f64,
        input: u64,
        output: u64,
        cache_read: u64,
        cache_write: u64,
        /// Tokens in the context window after the turn.
        ctx: u64,
        /// Size of the context window in tokens (0: unknown, older events).
        #[serde(default, skip_serializing_if = "crate::domain::serialization::is_default")]
        window: u64,
        ms: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    /// A harness session started: its id, model.
    Session {
        session: String,
        model: String,
    },
    /// The agent reported its state (`working`, `blocked`, `review`, `done`) with the `set_status` tool.
    Status {
        state: String,
        note: String,
    },
    /// The agent joined / left the thread.
    Join,
    Leave,
    /// A session failed or ended without a turn end.
    Error {
        message: String,
    },
    /// The agent stopped on a usage limit: the host sends it `continue` at AT (unix ms), with
    /// codehead open or not. AT 0: the wait is over, STATE says how: `back` (the agent works
    /// again), `off` (a message came first, the owner's no), `failed` (it did not come back).
    Resume {
        at: u64,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        state: String,
        /// The title of the sub-thread the agent waits in (empty: this thread).
        #[serde(default, skip_serializing_if = "String::is_empty")]
        sub: String,
    },
    /// The agent got a note of edits in its worktree since its last turn, not its own: SUMMARY
    /// (1 line: who, files, line ranges).
    Edits {
        summary: String,
        /// Bytes of the note the agent got (0: older events).
        #[serde(default, skip_serializing_if = "crate::domain::serialization::is_default")]
        size: u64,
    },
    /// A harness session of the agent started (new or resumed): bytes of codehead's part of its
    /// system prompt and of the codehead MCP tool schemas. The token report reads them.
    Prefix {
        system: u64,
        tools: u64,
    },
    /// The owner ran COMMAND in the thread's worktree (shell mode, `!` in the prompt): its
    /// OUTPUT (stdout and stderr, cut to 16 KB), its exit CODE (-1: 0 code, a signal / timeout),
    /// the DIR it ran in (older events: none).
    Shell {
        command: String,
        output: String,
        code: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dir: Option<String>,
    },
    /// The thread's sequence moved: OP `set`, `step`, `wait`, `answer`, `skip`, `jump`, `switch`,
    /// `queued`, `pending`, `role`, `finished`, `clear`; TEXT the line the thread shows.
    Sequence {
        op: String,
        text: String,
    },
    /// A subagent of the agent (its master) started: ID (the tool call that started it), PARENT
    /// (the subagent that started it; None: the master itself), what it does.
    SubStart {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent: Option<String>,
        description: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        agent_type: String,
        #[serde(default)]
        background: bool,
        /// Its task (cut to 2 KB): the master picks up from it when the subagent is lost.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        prompt: String,
    },
    /// More about subagent ID: its transcript file (Claude Code), its task id (`TaskStop`).
    SubInfo {
        id: String,
        transcript: String,
        task: String,
    },
    /// Subagent ID ended: STATE `done`, `failed`, `stopped` or `lost`; RESULT its report (or why).
    SubEnd {
        id: String,
        state: String,
        result: String,
    },
    /// Subagent ID, ended, runs again (its master sent it a message: Claude Code `SendMessage`).
    /// A later `SubEnd` ends it again.
    SubResume {
        id: String,
    },
    /// The agent's context shrank (`> compact`): HOW `native` (the harness compacted, BEFORE →
    /// AFTER tokens; 0: unknown) or `restart` (a fresh session, a side-model summary goes with its
    /// next message), `started` (asked, the result comes later), `failed` (NOTE: why).
    Compact {
        how: String,
        #[serde(default, skip_serializing_if = "crate::domain::serialization::is_default")]
        before: u64,
        #[serde(default, skip_serializing_if = "crate::domain::serialization::is_default")]
        after: u64,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        note: String,
    },
    /// A sub-thread of this thread (`>sub`): STATE `running` (started, TEXT: its task), `done` /
    /// `failed` (TEXT: its result), `held` (a message waits for the sub-threads to end).
    SubThread {
        id: String,
        title: String,
        state: String,
        text: String,
    },
    /// The owner moved the thread to REPO (the edit form): a new worktree on BRANCH; FROM, the
    /// work dir before, stays as it was.
    Moved {
        repo: String,
        branch: String,
        from: String,
    },
    /// A turn of the agent ended, 0 other agent at work: REFS of other work it moved
    /// (`engine::ref_guard`), LATER: what came or changed that runs as the owner later
    /// (`engine::later_guard`).
    Guard {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        refs: Vec<MovedRef>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        later: Vec<String>,
    },
}

/// A ref of other work an agent's turn moved: NAME (`refs/heads/main`), its object BEFORE the
/// turn (empty: a replace ref that came), AFTER it (None: gone), WHOSE work it is (`default
/// branch`, `thread "…"`, `checked out in ~/x`, `tag`, `replace ref`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct MovedRef {
    pub name: String,
    pub before: String,
    pub after: Option<String>,
    pub whose: String,
}

impl MovedRef {
    /// The command that puts the ref back.
    pub(crate) fn undo(&self) -> String {
        if self.before.is_empty() {
            format!("git update-ref -d {}", self.name)
        } else {
            format!("git update-ref {} {}", self.name, self.before)
        }
    }
}

/// What a guard event's REFS are, 1 line: `moved 1 branch of other work`.
pub(crate) fn refs_headline(refs: &[MovedRef]) -> String {
    let branches = refs.iter().all(|moved| moved.name.starts_with("refs/heads/"));

    let noun = match (branches, refs.len()) {
        (true, 1) => "branch",
        (true, _) => "branches",
        (false, 1) => "ref",
        (false, _) => "refs",
    };

    format!("moved {} {noun} of other work", refs.len())
}

/// What a guard event's LATER is, 1 line: `changed 1 thing that runs as you later`.
pub(crate) fn later_headline(later: &[String]) -> String {
    let what = if later.len() == 1 {
        "thing that runs"
    } else {
        "things that run"
    };

    format!("changed {} {what} as you later", later.len())
}

/// A guard event, 1 line (notifications).
pub(crate) fn guard_headline(refs: &[MovedRef], later: &[String]) -> String {
    let mut parts = Vec::new();

    if !refs.is_empty() {
        parts.push(refs_headline(refs));
    }

    if !later.is_empty() {
        parts.push(later_headline(later));
    }

    parts.join(" · ")
}
