use super::{Duration, Host, Instant, KID_DONE, KID_LOST, KID_TEXT, Kind, json, store};

impl Host {
    /// A sub-thread whose agents are done and idle for `KID_DONE`: its result goes to its parent, then it is deleted.
    pub(crate) fn kid_check(&mut self) {
        // the cheap checks first: a host at work (each harness line) reads 0 record
        let idle = self.kid.turns > 0
            && !self.sessions.values().any(|session| session.busy)
            && self.later.is_empty()
            && self.queue.is_empty()
            && self.asks.is_empty()
            && self.resume.is_empty()
            && !self.subagents.any()
            && !self.setup_running
            && !self.background_runs();

        if !idle {
            self.kid.idle_at = None;
            return;
        }

        let since = *self.kid.idle_at.get_or_insert_with(Instant::now);
        if since.elapsed() < KID_DONE {
            return;
        }

        let Ok(thread) = self.thread() else { return };
        let Some(main) = thread.of.clone() else { return };

        // a monitor or background command of its agents runs: not done (its result comes later)
        if crate::domain::monitors::watching(&self.id, &self.sessions.keys().cloned().collect::<Vec<_>>()) {
            self.kid.idle_at = None;
            return;
        }

        let events = store::events_tail(&self.id, 1 << 20);

        // its result: the last message of its agents (the agent that wrote it: the message's)
        let last = events.iter().rev().find_map(|event| match &event.kind {
            Kind::Text { text } if !text.trim().is_empty() => {
                Some((event.agent.clone().unwrap_or_default(), text.trim().to_string()))
            }
            _ => None,
        });
        let lead = thread.agents.first().cloned().unwrap_or_default();

        let (state, agent, text) = match (self.kid.failed.values().next(), last) {
            (Some(failure), _) => ("failed", lead, failure.clone()),
            (None, Some((agent, text))) => ("done", agent, text),
            (None, None) => ("done", lead, "0 text from its agents".into()),
        };

        let text: String = text.chars().take(KID_TEXT).collect();
        let _ = crate::engine::client::call(
            &main,
            &json!({"op": "sub_done", "id": self.id, "title": thread.title, "agent": agent, "state": state, "text": text}),
        );

        // what its agents left running (a dev server): it ends with the sub-thread
        crate::domain::threads::drop_leftovers(&self.id);
        let _ = store::delete(&self.id);

        self.stopping = true;
    }

    /// Every 5 s: a sub-thread that is gone, or whose host is down `KID_LOST` after its start, ends as failed.
    pub(crate) fn kids_check(&mut self) {
        if self.kids_at.elapsed() < Duration::from_secs(5) {
            return;
        }

        self.kids_at = Instant::now();
        let Ok(thread) = self.thread() else { return };

        check_child_hosts(thread, self);

        self.deliver_later();
    }

    /// A step's check, the after-turn checks, a bench or a summary of this thread run: their end needs this process.
    pub(super) fn background_runs(&self) -> bool {
        self.checks_running > 0
            || !self.carrying.is_empty()
            || crate::engine::checks::running(&self.id)
            || crate::engine::bench::running(&self.id)
    }

    /// Sub-threads run, or this one did work its parent still waits for: the host stays.
    pub(super) fn family_waits(&self) -> bool {
        self.thread()
            .is_ok_and(|thread| !thread.kids.is_empty() || (thread.of.is_some() && self.kid.turns > 0))
    }
}

fn delete_lost_child(id: &str, child: store::Thread) -> (std::string::String, std::string::String, &str) {
    crate::domain::threads::drop_leftovers(id);
    let _ = store::delete(id);

    (
        child.title,
        child.agents.first().cloned().unwrap_or_default(),
        "its host ended before its agents were done",
    )
}

fn report_lost_child(id: &str, why: Option<(String, String, &str)>, host: &mut Host) {
    if let Some((title, agent, text)) = why {
        let _ = host
            .cmd(&json!({"op": "sub_done", "id": id, "title": title, "agent": agent, "state": "failed", "text": text}));
    }
}

fn check_child_hosts(thread: store::Thread, host: &mut Host) {
    for id in thread.kids {
        let why = match store::load(&id) {
            None => Some((
                String::new(),
                String::new(),
                "the sub-thread is gone (deleted before its end)",
            )),
            // never a thread of another parent: 0 delete
            Some(child) if child.of.as_deref() != Some(host.id.as_str()) => None,
            Some(child)
                if !crate::engine::client::alive(&id)
                    && crate::engine::now_ms().saturating_sub(child.created) > KID_LOST =>
            {
                Some(delete_lost_child(&id, child))
            }
            Some(_) => None,
        };

        report_lost_child(&id, why, host);
    }
}
