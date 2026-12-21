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
    /// codehead's own checks after a turn: RUNNING at the start, RUNS at the end. MOVED: a file changed while they ran.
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
    /// The host scans the owner's $HOME before the agent's spawn: the card shows `scanning…` until DONE.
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
    /// The agent hit a usage limit: the host sends `continue` at AT (unix ms). AT 0: the wait is over, STATE says how.
    Resume {
        at: u64,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        state: String,
        /// The title of the sub-thread the agent waits in (empty: this thread).
        #[serde(default, skip_serializing_if = "String::is_empty")]
        sub: String,
    },
    /// The agent got a note of edits in its worktree that were not its own. SUMMARY: 1 line (who, files, line ranges).
    Edits {
        summary: String,
        /// Bytes of the note the agent got (0: older events).
        #[serde(default, skip_serializing_if = "crate::domain::serialization::is_default")]
        size: u64,
    },
    /// The comments check after the agent's turn: SUMMARY, 1 line for the owner.
    Comments {
        summary: String,
    },
    /// A harness session started: bytes of codehead's system prompt part and MCP tool schemas, for the token report.
    Prefix {
        system: u64,
        tools: u64,
    },
    /// The owner ran COMMAND (`!` in the prompt). OUTPUT: cut to 16 KB; CODE -1: 0 code (a signal / timeout).
    Shell {
        command: String,
        output: String,
        code: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dir: Option<String>,
    },
    /// The thread's sequence moved: OP says how (`set`, `step`, `wait`, …), TEXT is the line the thread shows.
    Sequence {
        op: String,
        text: String,
    },
    /// A subagent started. ID: the tool call that started it; PARENT: the subagent that did, None: the master itself.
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
    /// Subagent ID, ended, runs again (its master sent it a message). A later `SubEnd` ends it again.
    SubResume {
        id: String,
    },
    /// The agent's context shrank. HOW: `native`, `restart`, `started`, `failed` (NOTE: why). Tokens 0: unknown.
    Compact {
        how: String,
        #[serde(default, skip_serializing_if = "crate::domain::serialization::is_default")]
        before: u64,
        #[serde(default, skip_serializing_if = "crate::domain::serialization::is_default")]
        after: u64,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        note: String,
    },
    /// A sub-thread of this thread: STATE `running` (TEXT: its task), `done` / `failed` (TEXT: its result) or `held`.
    SubThread {
        id: String,
        title: String,
        state: String,
        text: String,
    },
    /// The owner moved the thread to REPO: a new worktree on BRANCH; FROM, the work dir before, stays as it was.
    Moved {
        repo: String,
        branch: String,
        from: String,
    },
    /// A turn ended, 0 other agent at work. REFS: other work it moved; LATER: what runs as the owner later and changed.
    Guard {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        refs: Vec<MovedRef>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        later: Vec<String>,
    },
}

/// A ref of other work an agent's turn moved. BEFORE empty: a replace ref that came; AFTER None: gone.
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
