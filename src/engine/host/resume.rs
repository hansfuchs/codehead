use std::collections::{BTreeMap, HashMap};

use super::{Host, Instant, Kind, Value, json, store};

/// The text an agent gets when its usage window reset.
const RESUME_TEXT: &str = "[codehead: your usage limit window reset. Continue the task where you stopped.]";

/// The log's note of that text.
pub(crate) const RESUME_NOTE: &str = "continue · the usage limit window reset";

/// A `continue` that came to nothing goes again after this long (ms).
const RETRY: u64 = 60_000;

/// How often an agent gets `continue` before the owner is asked.
const TRIES: u32 = 3;

/// An agent's way back from a usage limit: it stays until the agent wrote or ran something.
pub(super) struct Comeback {
    /// When it gets `continue` (unix ms).
    at: u64,
    tries: u32,
    /// `continue` went out, 0 work of the agent since.
    sent: bool,
}

impl Comeback {
    fn at(at: u64) -> Self {
        Self {
            at,
            tries: 0,
            sent: false,
        }
    }

    #[cfg(test)]
    pub(super) fn set_due(&mut self) {
        self.at = 0;
    }

    /// The waits of thread.json (a new host goes on with them).
    pub(super) fn saved(waits: &BTreeMap<String, u64>) -> HashMap<String, Self> {
        waits.iter().map(|(agent, at)| (agent.clone(), Self::at(*at))).collect()
    }
}

impl Host {
    /// AGENT stopped on usage limit ERR: `continue` at the window's reset.
    pub(crate) fn schedule_resume(&mut self, agent: &str, err: &str) {
        let harness = super::events::usage_key(agent, self).unwrap_or_default();
        let at = resume_at(err, crate::engine::now_ms(), &harness);

        self.resume.insert(agent.to_string(), Comeback::at(at));
        self.save_resume(agent, Some(at));
        self.log_resume(agent, at, "");
    }

    fn save_resume(&self, agent: &str, at: Option<u64>) {
        let name = agent.to_string();

        let _ = store::update(&self.id, move |thread| {
            match at {
                Some(at) => thread.resume.insert(name, at),
                None => thread.resume.remove(&name),
            };
        });
    }

    /// AGENT's wait in the log; a sub-thread's in its main thread's log too (the owner reads that
    /// one).
    fn log_resume(&self, agent: &str, at: u64, state: &str) {
        self.log(
            Some(agent),
            Kind::Resume {
                at,
                state: state.into(),
                sub: String::new(),
            },
        );

        let Ok(thread) = self.thread() else { return };
        let Some(main) = thread.of else { return };
        let wait =
            json!({"op": "sub_wait", "id": self.id, "title": thread.title, "agent": agent, "at": at, "state": state});

        let _ = crate::engine::client::call(&main, &wait);
    }

    /// `sub_wait` {id, title, agent, at, state}: an agent of a sub-thread waits for its limit.
    pub(super) fn sub_wait(&self, request: &Value) -> Result<Value, String> {
        let text = |key: &str| request[key].as_str().unwrap_or_default().to_string();

        if self.thread()?.kids.contains(&text("id")) {
            self.log(
                Some(&text("agent")),
                Kind::Resume {
                    at: request["at"].as_u64().unwrap_or_default(),
                    state: text("state"),
                    sub: text("title"),
                },
            );
        }

        Ok(json!({}))
    }

    /// AGENT's turn was cut (its harness process ended, the host restarted): `continue` once, in
    /// its own session. 0 session to resume, or the cut turn came from such a `continue`: 0 retry.
    pub(crate) fn resume_cut(&mut self, agent: &str) {
        let known = self.thread().is_ok_and(|thread| thread.sessions.contains_key(agent));
        if !known || !retry_allowed(agent, &store::events(&self.id), crate::engine::now_ms()) {
            return;
        }

        self.log(
            None,
            Kind::Prompt {
                from: "codehead".into(),
                to: vec![agent.to_string()],
                text: CUT_NOTE.into(),
            },
        );

        if let Err(error) = self.deliver(agent, CUT_TEXT) {
            self.log(
                Some(agent),
                Kind::Error {
                    message: format!("auto resume: {error}"),
                },
            );
        }
    }

    /// AGENT's process ended mid-turn. UNSTARTED: the message that waited behind a compaction: it
    /// goes to the next process.
    pub(super) fn after_crash(&mut self, agent: &str, unstarted: Option<String>) {
        // back from its limit: the same `continue` again
        if self.resume.contains_key(agent) {
            self.retry_resume(agent);
            return;
        }

        match unstarted {
            Some(text) => super::sessions::deliver_or_fail(agent, &text, self),
            None => self.resume_cut(agent),
        }
    }

    /// A message for AGENT came first: its resume is off.
    pub(crate) fn cancel_resume(&mut self, agent: &str) {
        self.end_resume(agent, "off");
    }

    fn end_resume(&mut self, agent: &str, state: &str) {
        if self.resume.remove(agent).is_some() {
            self.save_resume(agent, None);
            self.log_resume(agent, 0, state);
        }
    }

    /// AGENT wrote or ran something: it is back.
    pub(super) fn resume_worked(&mut self, agent: &str) {
        if self.resume.get(agent).is_some_and(|back| back.sent) {
            self.end_resume(agent, "back");
        }
    }

    /// AGENT's turn ended (a usage limit: `schedule_resume` took it): with an ERROR the `continue`
    /// goes again, the owner's stop ends the wait.
    pub(super) fn resumed_turn_ended(&mut self, agent: &str, error: Option<&str>) {
        if !self.resume.get(agent).is_some_and(|back| back.sent) {
            return;
        }

        match error {
            None => self.end_resume(agent, "back"),
            Some(super::INTERRUPTED) => self.end_resume(agent, "off"),
            Some(error) if crate::domain::chat::usage_limit(error) => {}
            Some(_) => self.retry_resume(agent),
        }
    }

    /// AGENT's `continue` came to nothing: again in `RETRY`, `TRIES` times, then the owner is asked.
    fn retry_resume(&mut self, agent: &str) {
        let Some(back) = self.resume.get_mut(agent) else { return };

        if back.tries >= TRIES {
            self.end_resume(agent, "failed");
            self.kid.failed = Some(format!("{agent} did not come back after its limit"));
            return;
        }

        back.sent = false;
        back.at = crate::engine::now_ms() + RETRY;
    }

    /// Resumes due: `continue` to each agent (a message of codehead in the log).
    pub(crate) fn run_resumes(&mut self) {
        let now = crate::engine::now_ms();

        let due: Vec<String> = self
            .resume
            .iter()
            .filter(|(_, back)| !back.sent && back.at <= now)
            .map(|(agent, _)| agent.clone())
            .collect();

        for agent in due {
            self.send_resume(&agent);
        }
    }

    fn send_resume(&mut self, agent: &str) {
        if let Some(back) = self.resume.get_mut(agent) {
            back.sent = true;
            back.tries += 1;
        }

        self.last = Instant::now();
        self.log(
            None,
            Kind::Prompt {
                from: "codehead".into(),
                to: vec![agent.to_string()],
                text: RESUME_NOTE.into(),
            },
        );

        if let Err(message) = self.deliver(agent, RESUME_TEXT) {
            eprintln!("auto resume of {agent}: {message}");
            self.retry_resume(agent);
        }
    }
}

/// When usage limit ERR on HARNESS ends (unix ms, 1 min on top). The 5-hour limit: the `resets
/// 1:50pm` of ERR (local time, the next one). Another limit, or 0 time in ERR: the full plan
/// window that resets last. Neither: in 30 min.
pub(super) fn resume_at(err: &str, now: u64, harness: &str) -> u64 {
    let harness = harness.split('/').next().unwrap_or_default();

    let full = || {
        crate::engine::limits::read()
            .into_iter()
            .filter(|window| window.harness == harness && window.pct >= 99.5)
            .filter_map(|window| window.resets)
            .map(|seconds| seconds * 1000)
            .filter(|&reset_ms| reset_ms > now)
            .max()
    };

    let stated = reset_in(err, now);

    let reset = if err.to_ascii_lowercase().contains("5-hour") {
        stated.or_else(full)
    } else {
        full().or(stated)
    };

    reset.unwrap_or(now + 30 * 60_000) + 60_000
}

/// The time after `resets` in ERR (unix ms): a clock time, local, the next one after NOW.
fn reset_in(err: &str, now: u64) -> Option<u64> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();

    let captures = RE
        .get_or_init(|| {
            regex::Regex::new(r"(?i)resets\s+(?:at\s+)?(\d{1,2})(?::(\d{2}))?\s*(am|pm)?").expect("valid regex")
        })
        .captures(err)?;

    // `resets 23 Dec`: a date, no clock time
    if captures.get(2).is_none() && captures.get(3).is_none() {
        return None;
    }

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
}

/// The log's note of a `continue` after a cut turn: the next cut of that turn gets 0 retry.
pub(super) const CUT_NOTE: &str = "continue · the harness ended mid-turn";

/// The text an agent gets after a cut turn.
const CUT_TEXT: &str = "[codehead: your harness process ended mid-turn. Continue the task where you stopped.]";

/// A cut turn older than this stays cut (a host stopped for an archive, restarted days later).
const CUT_FRESH: u64 = 30 * 60_000;

/// AGENT's last turn in EVENTS came from a message other than a cut `continue` (paradev resumes
/// up to 8 times in 5 min; 1 retry per turn stops a crash loop at once), its last event under
/// `CUT_FRESH` before NOW.
pub(super) fn retry_allowed(agent: &str, events: &[store::Event], now: u64) -> bool {
    let mut prompt_was_retry = false;
    let mut turn_was_retry = false;
    let mut last = 0;

    for event in events {
        if event.agent.as_deref() == Some(agent) {
            last = event.ts;
        }

        match &event.kind {
            Kind::Prompt { from, to, text } if to.iter().any(|name| name == agent) => {
                prompt_was_retry = from == "codehead" && text == CUT_NOTE;
            }
            Kind::TurnStart if event.agent.as_deref() == Some(agent) => turn_was_retry = prompt_was_retry,
            _ => {}
        }
    }

    !turn_was_retry && now.saturating_sub(last) < CUT_FRESH
}
