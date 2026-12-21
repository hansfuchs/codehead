//! `compact`: an agent's context shrinks, its thread stays. The harness compacts natively when it
//! can (Claude Code `/compact`, Codex `thread/compact/start`, an ACP agent with a `compact`
//! command). Else the restart: the session ends, the side model writes a summary of the thread's
//! log, the agent's next message starts a fresh session with the summary on top.

use super::{Duration, Host, Instant, Kind, Value, json, store};

/// What every compaction keeps: the facts a summary loses first (Factory 2025: the file trail).
pub(crate) const FOCUS: &str = "Keep: the goal and the owner's words that set it; decisions and why; \
every file touched (path + what changed); failed approaches; open todos in order; commands to run and test.";

/// The note on top of the next message after a restart compaction.
const CARRY_HEAD: &str =
    "[codehead compact] Your session was compacted: a fresh session. The summary of the work so far:";

impl Host {
    /// `compact` `{agents?, min_share?}`: AGENTS (default: every agent with a session), idle
    /// ones only; `min_share`: only an agent whose last context share (%) reached it.
    pub(crate) fn compact_cmd(&mut self, request: &Value) -> Result<Value, String> {
        let thread = self.thread()?;
        let named: Vec<String> = request["agents"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|name| name.as_str().map(String::from))
            .collect();
        let min_share = request["min_share"].as_u64().unwrap_or_default();
        let shares = context_shares(&self.id);

        let candidates: Vec<String> = if named.is_empty() {
            thread.sessions.keys().cloned().collect()
        } else {
            named
        };

        let (ready, mut skipped): (Vec<String>, Vec<String>) = candidates.into_iter().partition(|agent| {
            shares.get(agent).copied().unwrap_or_default() >= min_share
                && !self.sessions.get(agent).is_some_and(|live| live.busy)
        });

        let mut done = Vec::new();

        for agent in ready {
            match self.compact_agent(&agent) {
                Ok(how) => done.push(json!({"agent": agent, "how": how})),
                Err(error) => skipped.push(format!("{agent}: {error}")),
            }
        }

        Ok(json!({"compacted": done, "skipped": skipped}))
    }

    /// Compact AGENT's idle session: `native` or `restart`.
    fn compact_agent(&mut self, agent: &str) -> Result<&'static str, String> {
        let thread = self.thread()?;
        if !thread.sessions.contains_key(agent) && !self.sessions.contains_key(agent) {
            return Err("0 session".into());
        }

        self.ensure(agent)?;
        let live = self.sessions.get_mut(agent).ok_or("0 session")?;

        if !live.session.compact(FOCUS)? {
            self.restart_compact(agent)?;
            return Ok("restart");
        }

        // Claude Code and ACP: `/compact` runs as a turn (its result ends it); Codex: 0 turn
        if thread_harness(agent) != "codex" {
            live.busy = true;
            live.behind.compacts();
            self.log(Some(agent), Kind::TurnStart);
        }

        self.log(Some(agent), compact_event("started", "native"));

        Ok("native")
    }

    /// The restart: the session ends now, the summary comes from a side job (minutes).
    fn restart_compact(&mut self, agent: &str) -> Result<(), String> {
        if let Some(mut live) = self.sessions.remove(agent) {
            live.session.kill();
        }

        store::update(&self.id, |thread| {
            thread.sessions.remove(agent);
        })?;

        self.log(
            Some(agent),
            compact_event("started", "fresh session, summary on its way"),
        );

        let (id, agent) = (self.id.clone(), agent.to_string());

        std::thread::spawn(move || write_carry(&id, &agent));

        Ok(())
    }

    /// AGENT's next turn after its cache went cold at a context of `HEAVY_TOKENS` or more: a
    /// native compaction first. Its summary re-reads the context once, every later turn reads the
    /// small one (logs: 42 cold turns at 150k+ re-wrote 11.2M tokens). Claude Code only: its
    /// `/compact` is a turn, the message waits behind it in its input.
    pub(crate) fn compact_if_cold(&mut self, agent: &str) {
        let harness = thread_harness(agent);
        if harness.split('/').next() != Some("claude") {
            return;
        }

        let Some((ended, ctx)) = last_turn_end(&self.id, agent) else {
            return;
        };

        let now = crate::engine::now_ms();
        if !cold_and_heavy(&harness, ended, ctx, now) {
            return;
        }

        let Some(live) = self.sessions.get_mut(agent).filter(|live| !live.busy) else {
            return;
        };

        if live.session.compact(FOCUS).is_ok() {
            live.behind.compacts();
            self.log(Some(agent), compact_event("started", "native · cache cold"));
        }
    }

    /// The summary of AGENT's compacted session, on top of TEXT (once).
    pub(crate) fn take_carry(&mut self, agent: &str, text: &str) -> String {
        let Ok(thread) = self.thread() else {
            return text.to_string();
        };
        let Some(carry) = thread.carry.get(agent).cloned() else {
            return text.to_string();
        };

        let _ = store::update(&self.id, |stored| {
            stored.carry.remove(agent);
        });

        format!("{CARRY_HEAD}\n\n{carry}\n\n---\n\n{text}")
    }
}

/// How long a message may wait for its turn after the compaction before it goes again.
const START_GRACE: Duration = Duration::from_mins(1);

/// The messages sent while a compaction runs: the harness starts them after the compaction's own
/// turn, so the agent is not idle at that turn's end.
#[derive(Default)]
pub(super) struct Behind {
    compacting: bool,
    texts: Vec<String>,
    /// The compaction ended, 0 sign of the messages' turn since.
    since: Option<Instant>,
    /// What the compaction cost: the next turn's end carries it.
    cost: f64,
}

impl Behind {
    pub(super) fn compacts(&mut self) {
        self.compacting = true;
    }

    pub(super) fn sent(&mut self, text: &str) {
        if self.compacting {
            self.texts.push(text.to_string());
        }
    }

    /// A turn ended at COST: true when it was the compaction's and a message waits behind it.
    pub(super) fn compaction_ended(&mut self, cost: f64) -> bool {
        if !std::mem::take(&mut self.compacting) || self.texts.is_empty() {
            return false;
        }

        self.since = Some(Instant::now());
        self.cost += cost;

        true
    }

    /// The messages' turn runs (its first sign came).
    pub(super) fn started(&mut self) {
        if self.since.take().is_some() {
            self.texts.clear();
        }
    }

    pub(super) fn take_cost(&mut self) -> f64 {
        std::mem::take(&mut self.cost)
    }

    /// The messages whose turn never started: their process is gone, they go to the next one.
    pub(super) fn take_unstarted(&mut self) -> Option<String> {
        self.since = None;
        self.compacting = false;

        (!self.texts.is_empty()).then(|| std::mem::take(&mut self.texts).join("\n\n"))
    }

    pub(super) fn take_overdue(&mut self) -> Option<String> {
        if self.since?.elapsed() < START_GRACE {
            return None;
        }

        self.take_unstarted()
    }

    #[cfg(test)]
    pub(super) fn set_overdue(&mut self) {
        self.since = Instant::now().checked_sub(START_GRACE);
    }
}

impl Host {
    /// Messages whose turn did not start `START_GRACE` after the compaction before them: again,
    /// once. A started turn (any sign of it) took them already.
    pub(super) fn resend_overdue(&mut self) {
        let overdue: Vec<(String, String)> = self
            .sessions
            .iter_mut()
            .filter_map(|(agent, live)| Some((agent.clone(), live.behind.take_overdue()?)))
            .collect();

        for (agent, text) in overdue {
            let sent = self.sessions.get_mut(&agent).map(|live| live.session.prompt(&text));
            let error = sent.and_then(Result::err);

            self.log_error(&agent, error);
        }
    }

    fn log_error(&mut self, agent: &str, error: Option<String>) {
        if let Some(message) = error {
            self.log(Some(agent), Kind::Error { message });
        }
    }

    /// KIND ends the compaction before AGENT's waiting message. Else a turn's end: the cost of
    /// the compaction before it is added.
    pub(super) fn ends_compaction(&mut self, agent: &str, kind: &mut Kind) -> bool {
        let Kind::TurnEnd { cost, error, .. } = kind else {
            return false;
        };
        if self.compaction_ended(agent, *cost, error.as_deref()) {
            return true;
        }

        *cost += self.sessions.get_mut(agent).map_or(0.0, |live| live.behind.take_cost());

        false
    }

    /// The compaction before AGENT's waiting message ended (ERROR: it failed): the agent stays at
    /// work, its message is next.
    pub(super) fn compaction_ended(&mut self, agent: &str, cost: f64, error: Option<&str>) -> bool {
        let waits = self
            .sessions
            .get_mut(agent)
            .is_some_and(|live| live.behind.compaction_ended(cost));

        if waits && let Some(error) = error {
            self.log(Some(agent), compact_event("failed", error));
        }

        waits
    }
}

/// The side model's summary of thread ID for AGENT into the thread (`carry`), its event in the
/// log. Blocking: runs on its own thread.
fn write_carry(id: &str, agent: &str) {
    let Some(thread) = store::load(id) else { return };
    let prompt = format!(
        "Summarize this coding thread for agent {agent}, who continues it with 0 memory. {FOCUS} \
Markdown `##` sections. Max. 400 words. Facts only.\n\n# Task\n\n{}\n\n# Thread log\n{}",
        thread.task,
        crate::domain::handoff::transcript(id)
    );
    let answer = crate::domain::handoff::ask(
        id,
        &thread.work_dir(),
        "You compact a coding agent's context. Output only the summary.",
        &prompt,
    );

    let event = match answer {
        Ok(summary) => {
            let facts = crate::domain::handoff::facts(&thread);

            let saved = store::update(id, |stored| {
                stored
                    .carry
                    .insert(agent.to_string(), format!("{}\n\n{facts}", summary.trim()));
            });

            match saved {
                Ok(_) => restart_event(),
                Err(error) => compact_event("failed", &error),
            }
        }
        Err(error) => compact_event("failed", &format!("summary: {error}")),
    };

    let _ = store::append(id, &store::Event::new(Some(agent), event));
}

fn restart_event() -> Kind {
    Kind::Compact {
        how: "restart".into(),
        before: 0,
        after: 0,
        note: String::new(),
    }
}

fn compact_event(how: &str, note: &str) -> Kind {
    Kind::Compact {
        how: how.into(),
        before: 0,
        after: 0,
        note: note.into(),
    }
}

/// A context of CTX tokens whose last turn ended at ENDED (unix ms) is worth a compaction at NOW.
pub(crate) fn cold_and_heavy(harness: &str, ended: u64, ctx: u64, now: u64) -> bool {
    ctx >= crate::domain::cache::HEAVY_TOKENS && !crate::domain::cache::warm(harness, ended, now)
}

/// AGENT's last turn end in thread ID: when (unix ms), its context (tokens).
fn last_turn_end(id: &str, agent: &str) -> Option<(u64, u64)> {
    store::events(id)
        .iter()
        .rev()
        .find_map(|event| match (&event.agent, &event.kind) {
            (Some(name), Kind::TurnEnd { ctx, .. }) if name == agent => Some((event.ts, *ctx)),
            _ => None,
        })
}

fn thread_harness(agent: &str) -> String {
    super::roster::get(agent).map_or_default(|profile| profile.harness)
}

/// Per agent of thread ID: the context share (%) of its last turn end, weighted by its size
/// (`cache::weighted_share`). 0: unknown window.
pub(crate) fn context_shares(id: &str) -> std::collections::HashMap<String, u64> {
    let mut shares = std::collections::HashMap::new();

    for event in store::events(id) {
        let (Some(agent), Kind::TurnEnd { ctx, window, .. }) = (&event.agent, &event.kind) else {
            continue;
        };

        if *window > 0 {
            shares.insert(
                agent.clone(),
                crate::domain::cache::weighted_share(ctx * 100 / window, *ctx),
            );
        }
    }

    shares
}
