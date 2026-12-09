use super::{Host, Instant, Kind, RESUME_TEXT, resume_at, store};

impl Host {
    /// AGENT stopped on usage limit ERR: `continue` at the window's reset.
    pub(crate) fn schedule_resume(&mut self, agent: &str, err: &str) {
        let harness = super::events::usage_key(agent, self).unwrap_or_default();

        let at = resume_at(err, crate::engine::now_ms(), &harness);

        self.resume.insert(agent.to_string(), at);
        let name = agent.to_string();

        let _ = store::update(&self.id, move |thread| {
            thread.resume.insert(name, at);
        });

        self.log(Some(agent), Kind::Resume { at });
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

        deliver_resumed_turn(agent, CUT_TEXT, self);
    }

    /// A message for AGENT came first: its resume is off.
    pub(crate) fn cancel_resume(&mut self, agent: &str) {
        remove_pending_resume(agent, self);
    }

    /// Resumes due: `continue` to each agent (a message of codehead in the log).
    pub(crate) fn run_resumes(&mut self) {
        let now = crate::engine::now_ms();
        let due: Vec<String> = self
            .resume
            .iter()
            .filter(|(_, at)| **at <= now)
            .map(|(agent, _)| agent.clone())
            .collect();

        for agent in due {
            self.cancel_resume(&agent);
            self.last = Instant::now();
            self.log(
                None,
                Kind::Prompt {
                    from: "codehead".into(),
                    to: vec![agent.clone()],
                    text: "continue · the usage limit window reset".into(),
                },
            );

            deliver_resumed_turn(&agent, RESUME_TEXT, self);
        }
    }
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

fn deliver_resumed_turn(agent: &str, text: &str, host: &mut Host) {
    if let Err(error) = host.deliver(agent, text) {
        host.log(
            Some(agent),
            Kind::Error {
                message: format!("auto resume: {error}"),
            },
        );
    }
}

fn remove_pending_resume(agent: &str, host: &mut Host) {
    if host.resume.remove(agent).is_some() {
        let name = agent.to_string();

        let _ = store::update(&host.id, move |thread| {
            thread.resume.remove(&name);
        });

        host.log(Some(agent), Kind::Resume { at: 0 });
    }
}
